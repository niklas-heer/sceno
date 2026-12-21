// Compare the Rust release CLI with a previous Sceno executable on Linux.
// Run from the repository root with rust/target/release/sceno built:
//   cargo run --locked --manifest-path rust/Cargo.toml --example benchmark -- /path/to/previous/sceno
//
// Each sample starts a new process and alternates which executable runs first.
// One warmup per executable is discarded. Linux reports peak memory in KiB.
#[cfg(not(target_os = "linux"))]
fn main() {
    eprintln!("This benchmark needs Linux peak RSS counters.");
    std::process::exit(1);
}

#[cfg(target_os = "linux")]
fn main() -> std::io::Result<()> {
    linux::run()
}

#[cfg(target_os = "linux")]
mod linux {
    use std::io;
    use std::os::unix::process::ExitStatusExt;
    use std::path::{Path, PathBuf};
    use std::process::{Command, ExitStatus, Stdio};
    use std::time::{Duration, Instant};
    use std::{env, fs, process};

    fn sample(bin: &Path, args: &[String]) -> io::Result<(Duration, libc::c_long)> {
        let start = Instant::now();
        let child = Command::new(bin)
            .args(args)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()?;
        let mut status = 0;
        let mut usage = std::mem::MaybeUninit::<libc::rusage>::uninit();
        loop {
            // SAFETY: wait only for our child, writing status and resource usage
            // into live, correctly aligned storage. Retry interrupted waits.
            let pid = unsafe {
                libc::wait4(
                    child.id() as libc::pid_t,
                    &mut status,
                    0,
                    usage.as_mut_ptr(),
                )
            };
            if pid > 0 {
                break;
            }
            let error = io::Error::last_os_error();
            if error.kind() != io::ErrorKind::Interrupted {
                return Err(error);
            }
        }
        let elapsed = start.elapsed();
        let status = ExitStatus::from_raw(status);
        if !status.success() {
            return Err(io::Error::other(format!(
                "{} {}: {status}",
                bin.display(),
                args.join(" ")
            )));
        }
        // SAFETY: a successful wait4 initialized the rusage structure.
        Ok((elapsed, unsafe { usage.assume_init() }.ru_maxrss))
    }

    fn median<T: Ord + Copy>(mut values: Vec<T>) -> T {
        values.sort();
        values[values.len() / 2]
    }

    pub fn run() -> io::Result<()> {
        let reference = env::args_os()
            .nth(1)
            .map(PathBuf::from)
            .ok_or_else(|| io::Error::other("Pass the path to a previous Sceno executable"))?;
        let target = env::var_os("CARGO_TARGET_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("rust/target"));
        let tmp = target.join(format!("sceno-measure-{}", process::id()));
        fs::create_dir(&tmp)?;
        let result = measure([reference, target.join("release/sceno")], &tmp);
        result.and(fs::remove_dir_all(&tmp))
    }

    fn measure(engines: [PathBuf; 2], tmp: &Path) -> io::Result<()> {
        println!("input,command,binary,samples,median_ms,median_peak_kib");
        for name in ["relative-placement", "self-service", "slides-demo"] {
            for command in ["validate", "render"] {
                let samples = if command == "render" { 5 } else { 9 };
                let mut elapsed: [Vec<Duration>; 2] = Default::default();
                let mut memory: [Vec<libc::c_long>; 2] = Default::default();
                for i in 0..=samples {
                    for j in 0..engines.len() {
                        let idx = (i + j) % 2;
                        let mut args = vec![
                            command.to_string(),
                            "-i".into(),
                            format!("examples/{name}.kdl"),
                        ];
                        if command == "render" {
                            let out = tmp.join(idx.to_string());
                            args.extend(["--all".into(), "-o".into(), out.display().to_string()]);
                        } else {
                            args.push("--json".into());
                        }
                        let (duration, peak) = sample(&engines[idx], &args)?;
                        if i > 0 {
                            elapsed[idx].push(duration);
                            memory[idx].push(peak);
                        }
                    }
                }
                for (j, bin) in engines.iter().enumerate() {
                    println!(
                        "{name},{command},{},{samples},{:.2},{}",
                        bin.display(),
                        median(elapsed[j].clone()).as_secs_f64() * 1000.0,
                        median(memory[j].clone()),
                    );
                }
            }
        }
        Ok(())
    }
}
