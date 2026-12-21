//! Morrow components: small, pure scripts that expand compact input text into a complete
//! Sceno KDL document.
//!
//! A component is one Morrow module that exports
//!
//! ```text
//! pub fn expand(input: String) -> Result<String, String>
//! ```
//!
//! (a plain `-> String` return is accepted too). [`expand`] compiles the script, checks that
//! it is pure and has that signature, runs it under fixed VM limits, and returns the KDL text.
//! It does not parse or lay out the result: callers feed the KDL through the normal parser,
//! geometry and validation pipeline, exactly as if a person had written it.
//!
//! Scripts may import the bundled pure `std.*` core modules (`std.text`, `std.math`, ...).
//! They cannot declare `extern fn`, so they have no host calls and no file or network access.
//!
//! Interactive callers expand the same script on every input change, so each thread keeps
//! the last program that compiled and passed the contract checks, keyed by the exact script
//! text. Only that verified, immutable program is reused: every call still checks the size
//! limits, runs on a fresh VM with its own fuel and memory budget, and checks the output size.
//! A script that fails to compile or breaks the contract empties the slot.

use std::cell::RefCell;
use std::sync::Arc;

use morrow::{CompileLimits, CompileOptions, HostValue, Limits, Program, SourceSet, TypeRef};

/// Name of the function every component exports.
pub const EXPORT: &str = "expand";
/// Largest accepted component script, in bytes.
pub const MAX_SCRIPT_BYTES: usize = 64 * 1024;
/// Largest accepted component input, in bytes.
pub const MAX_INPUT_BYTES: usize = 32 * 1024;
/// Largest accepted KDL result, in bytes.
pub const MAX_OUTPUT_BYTES: usize = 256 * 1024;
/// VM budget for one expansion.
pub const LIMITS: Limits = Limits {
    fuel: 5_000_000,
    memory_bytes: 16 * 1024 * 1024,
    call_depth: 64,
};

const MODULE: &str = "component";

/// Expand `input` with the Morrow component `script` and return the generated KDL.
///
/// Errors are human-readable strings: compile diagnostics, a contract violation (externs,
/// wrong signature), a VM trap such as running out of fuel, or the script's own `Err` message.
pub fn expand(script: &str, input: &str) -> Result<String, String> {
    if script.len() > MAX_SCRIPT_BYTES {
        return Err(format!(
            "component script is {} bytes; the limit is {MAX_SCRIPT_BYTES}",
            script.len()
        ));
    }
    if input.len() > MAX_INPUT_BYTES {
        return Err(format!(
            "component input is {} bytes; the limit is {MAX_INPUT_BYTES}",
            input.len()
        ));
    }

    let program = cached_program(script)?;

    let args = [HostValue::String(input.to_owned())];
    let kdl: String =
        morrow::eval_pure(&program, EXPORT, &args, LIMITS).map_err(|err| match err {
            morrow::ConfigError::Domain(message) => message,
            other => format!("component failed: {other}"),
        })?;
    if kdl.len() > MAX_OUTPUT_BYTES {
        return Err(format!(
            "component produced {} bytes of KDL; the limit is {MAX_OUTPUT_BYTES}",
            kdl.len()
        ));
    }
    Ok(kdl)
}

thread_local! {
    /// One slot per thread: the exact script text and its verified program.
    static LAST_PROGRAM: RefCell<Option<(String, Arc<Program>)>> = const { RefCell::new(None) };
}

/// Return the verified program for `script`, reusing this thread's slot when the script text
/// is identical. A failed compile or contract check clears the slot.
fn cached_program(script: &str) -> Result<Arc<Program>, String> {
    let hit = LAST_PROGRAM.with_borrow(|slot| match slot {
        Some((cached, program)) if cached == script => Some(Arc::clone(program)),
        _ => None,
    });
    if let Some(program) = hit {
        return Ok(program);
    }
    let result = compile(script);
    LAST_PROGRAM.with_borrow_mut(|slot| {
        *slot = result
            .as_ref()
            .ok()
            .map(|program| (script.to_owned(), Arc::clone(program)));
    });
    result
}

/// Compile `script` and check the component contract: pure, exporting `expand(String)`.
fn compile(script: &str) -> Result<Arc<Program>, String> {
    let mut sources = SourceSet::new();
    sources
        .add(MODULE, script)
        .map_err(|err| format!("component script rejected: {err}"))?;
    let options = CompileOptions {
        limits: CompileLimits {
            max_source_bytes: MAX_SCRIPT_BYTES,
            ..CompileLimits::default()
        },
        include_tests: false,
    };
    let program = morrow::compile_with_options(&sources, MODULE, &options)
        .map_err(|err| format!("component does not compile:\n{err}"))?;

    if let Some(ext) = program.externs.first() {
        return Err(format!(
            "component declares extern `{}`; components must be pure",
            ext.qualified_name
        ));
    }
    let Some((_, func)) = program.find_export(EXPORT) else {
        return Err(format!(
            "component must export `pub fn {EXPORT}(input: String) -> Result<String, String>`"
        ));
    };
    let returns_text = match &func.sig.ret {
        TypeRef::String => true,
        TypeRef::Result(ok, err) => **ok == TypeRef::String && **err == TypeRef::String,
        _ => false,
    };
    if func.sig.params != [TypeRef::String] || !returns_text {
        return Err(format!(
            "component `{EXPORT}` has signature {}; expected (String) -> Result<String, String>",
            describe_sig(&program.types, &func.sig.params, &func.sig.ret)
        ));
    }
    Ok(program)
}

fn describe_sig(types: &morrow::TypeTable, params: &[TypeRef], ret: &TypeRef) -> String {
    let params: Vec<String> = params.iter().map(|p| p.display_with(types)).collect();
    format!("({}) -> {}", params.join(", "), ret.display_with(types))
}

#[cfg(test)]
mod tests {
    use super::*;

    const DEPLOY_SCRIPT: &str = include_str!("../examples/deploy-flow.mr");
    const DEPLOY_INPUT: &str = include_str!("../examples/deploy-flow.input");
    const DEPLOY_KDL: &str = include_str!("../examples/deploy-flow.kdl");

    #[test]
    fn deploy_flow_matches_checked_in_kdl() {
        let kdl = expand(DEPLOY_SCRIPT, DEPLOY_INPUT).unwrap();
        assert_eq!(kdl, DEPLOY_KDL);
    }

    #[test]
    fn deploy_flow_places_stages_relative_to_each_other() {
        let kdl = expand(DEPLOY_SCRIPT, DEPLOY_INPUT).unwrap();
        assert!(kdl.contains("shape box build \"Build\""), "{kdl}");
        assert!(kdl.contains("rightOf=build"), "{kdl}");
        assert!(kdl.contains("shape box staging \"Staging\""), "{kdl}");
        assert!(kdl.contains("below=approve"), "{kdl}");
        assert!(kdl.contains("leftOf=staging"), "{kdl}");
        assert!(
            kdl.contains("edge approve -> staging fromSide=bottom toSide=top label=\"approved\"")
        );
        assert!(kdl.contains("edge production -> staging fromSide=bottom toSide=bottom dashed=true label=\"rollback\""));
        assert!(kdl.contains("near=approve"), "{kdl}");
    }

    #[test]
    fn deploy_flow_escapes_text_and_dedupes_ids() {
        let input = "title Say \"hi\" \\ there\nstage Build\nstage Build | again\nstage 2nd step\n";
        let kdl = expand(DEPLOY_SCRIPT, input).unwrap();
        assert!(
            kdl.starts_with("diagram title=\"Say \\\"hi\\\" \\\\ there\""),
            "{kdl}"
        );
        assert!(kdl.contains("shape box build-2 \"Build\""), "{kdl}");
        assert!(kdl.contains("shape box s-2nd-step \"2nd step\""), "{kdl}");
    }

    #[test]
    fn deploy_flow_reports_input_errors_with_lines() {
        let err = expand(DEPLOY_SCRIPT, "stage A\nfrobnicate x\n").unwrap_err();
        assert_eq!(err, "line 2: unknown directive `frobnicate`");
        let err = expand(DEPLOY_SCRIPT, "stage A\nlink A -> Nope\n").unwrap_err();
        assert_eq!(err, "line 2: no stage named `Nope`");
        let err = expand(DEPLOY_SCRIPT, "stage A | x | Bad Icon\n").unwrap_err();
        assert!(err.contains("line 1: icon"), "{err}");
        let err = expand(DEPLOY_SCRIPT, "# nothing\n").unwrap_err();
        assert_eq!(err, "add at least one `stage` line");
        let many: String = (0..30).map(|i| format!("stage S{i}\n")).collect();
        let err = expand(DEPLOY_SCRIPT, &many).unwrap_err();
        assert!(err.contains("at most 24"), "{err}");
    }

    #[test]
    fn rejects_oversized_script_and_input() {
        let big = "x".repeat(MAX_INPUT_BYTES + 1);
        assert!(expand(DEPLOY_SCRIPT, &big).unwrap_err().contains("input"));
        let script = " ".repeat(MAX_SCRIPT_BYTES + 1);
        assert!(expand(&script, "").unwrap_err().contains("script"));
    }

    #[test]
    fn rejects_externs() {
        let script = "extern fn read_file(path: String) -> String\n\
                      pub fn expand(input: String) -> Result<String, String> {\n\
                          Ok(read_file(input))\n\
                      }\n";
        let err = expand(script, "/etc/passwd").unwrap_err();
        assert!(err.contains("extern"), "{err}");
    }

    #[test]
    fn rejects_wrong_signature_and_missing_export() {
        let err = expand("pub fn expand(n: Int) -> String { \"\" }\n", "").unwrap_err();
        assert!(
            err.contains("expected (String) -> Result<String, String>"),
            "{err}"
        );
        let err = expand("pub fn other(s: String) -> String { s }\n", "").unwrap_err();
        assert!(err.contains("must export"), "{err}");
    }

    #[test]
    fn accepts_plain_string_return() {
        let script = "pub fn expand(input: String) -> String {\n\
                          \"diagram title=\\\"\" + input + \"\\\" {\\n  shape box a \\\"A\\\"\\n}\\n\"\n\
                      }\n";
        let kdl = expand(script, "Hi").unwrap();
        assert_eq!(kdl, "diagram title=\"Hi\" {\n  shape box a \"A\"\n}\n");
    }

    #[test]
    fn reports_compile_errors() {
        let err = expand("pub fn expand(input: String) -> String { nope }\n", "").unwrap_err();
        assert!(err.starts_with("component does not compile"), "{err}");
    }

    #[test]
    fn stops_runaway_scripts() {
        let script = "pub fn expand(input: String) -> String {\n\
                          let mut n = 0\n\
                          while true { n += 1 }\n\
                          input\n\
                      }\n";
        let err = expand(script, "").unwrap_err();
        assert!(err.starts_with("component failed"), "{err}");
    }

    #[test]
    fn bounds_memory_growth() {
        let script = "pub fn expand(input: String) -> String {\n\
                          let mut s = \"xxxxxxxxxxxxxxxx\"\n\
                          for _ in 0..40 { s = s + s }\n\
                          s\n\
                      }\n";
        let err = expand(script, "").unwrap_err();
        assert!(err.starts_with("component failed"), "{err}");
    }

    fn cached() -> Option<(String, Arc<Program>)> {
        LAST_PROGRAM.with_borrow(Clone::clone)
    }

    fn clear_cache() {
        LAST_PROGRAM.with_borrow_mut(|slot| *slot = None);
    }

    const ECHO: &str = "pub fn expand(input: String) -> String { input }\n";

    #[test]
    fn reuses_program_for_identical_script() {
        clear_cache();
        let first = expand(DEPLOY_SCRIPT, DEPLOY_INPUT).unwrap();
        let (script, program) = cached().expect("cached after success");
        assert_eq!(script, DEPLOY_SCRIPT);
        let second = expand(DEPLOY_SCRIPT, "stage Only\n").unwrap();
        assert!(Arc::ptr_eq(&program, &cached().unwrap().1));
        assert!(second.contains("shape box only \"Only\""), "{second}");
        assert_eq!(expand(DEPLOY_SCRIPT, DEPLOY_INPUT).unwrap(), first);
        assert!(Arc::ptr_eq(&program, &cached().unwrap().1));
    }

    #[test]
    fn keeps_one_slot_keyed_by_exact_script() {
        clear_cache();
        expand(DEPLOY_SCRIPT, DEPLOY_INPUT).unwrap();
        // A one-byte difference is a different script and replaces the slot.
        let edited = format!("{ECHO} ");
        assert_eq!(expand(ECHO, "a").unwrap(), "a");
        let echo = cached().unwrap();
        assert_eq!(echo.0, ECHO);
        assert_eq!(expand(&edited, "b").unwrap(), "b");
        let (script, program) = cached().unwrap();
        assert_eq!(script, edited);
        assert!(!Arc::ptr_eq(&program, &echo.1));
    }

    #[test]
    fn failed_compile_or_contract_clears_the_slot() {
        clear_cache();
        expand(ECHO, "a").unwrap();
        let broken = "pub fn expand(input: String) -> String { nope }\n";
        assert!(
            expand(broken, "a")
                .unwrap_err()
                .starts_with("component does not compile")
        );
        assert!(cached().is_none());

        expand(ECHO, "a").unwrap();
        let wrong = "pub fn expand(n: Int) -> String { \"\" }\n";
        assert!(
            expand(wrong, "a")
                .unwrap_err()
                .contains("expected (String)")
        );
        assert!(cached().is_none());

        expand(ECHO, "a").unwrap();
        let impure = "extern fn read_file(path: String) -> String\n\
                      pub fn expand(input: String) -> String { read_file(input) }\n";
        assert!(expand(impure, "a").unwrap_err().contains("extern"));
        assert!(cached().is_none());
        // The failing script is compiled and rejected again, never served from the slot.
        assert!(expand(broken, "a").is_err());
        assert!(cached().is_none());
    }

    #[test]
    fn runtime_errors_keep_the_verified_program() {
        clear_cache();
        let err = expand(DEPLOY_SCRIPT, "frobnicate x\n").unwrap_err();
        assert_eq!(err, "line 1: unknown directive `frobnicate`");
        let program = cached().expect("program compiled and passed checks").1;
        expand(DEPLOY_SCRIPT, DEPLOY_INPUT).unwrap();
        assert!(Arc::ptr_eq(&program, &cached().unwrap().1));
    }

    #[test]
    fn enforces_limits_on_cached_program() {
        clear_cache();
        expand(ECHO, "warm").unwrap();
        let big = "x".repeat(MAX_INPUT_BYTES + 1);
        assert!(expand(ECHO, &big).unwrap_err().contains("input"));
        let wide = "x".repeat(MAX_INPUT_BYTES);
        let script = "pub fn expand(input: String) -> String {\n\
                          let mut s = input\n\
                          for _ in 0..4 { s = s + s }\n\
                          s\n\
                      }\n";
        assert_eq!(expand(script, "ab").unwrap().len(), 32);
        assert!(expand(script, &wide).unwrap_err().contains("KDL"));
        assert!(cached().is_some());
    }

    #[test]
    fn each_call_gets_fresh_fuel() {
        clear_cache();
        let script = "pub fn expand(input: String) -> String {\n\
                          let mut n = 0\n\
                          while n < 400000 { n += 1 }\n\
                          input\n\
                      }\n";
        expand(script, "").unwrap();
        let program = cached().unwrap().1;
        let args = [HostValue::String(String::new())];
        let used = morrow::eval_pure_value(&program, EXPORT, &args, LIMITS)
            .unwrap()
            .stats
            .fuel_used;
        assert!(used > LIMITS.fuel / 2 && used < LIMITS.fuel, "{used}");
        // Two calls together exceed one budget, so each must start with a full tank.
        for _ in 0..3 {
            assert_eq!(expand(script, "ok").unwrap(), "ok");
        }
    }

    #[test]
    fn runaway_scripts_stay_cached_and_trap_every_call() {
        clear_cache();
        let script = "pub fn expand(input: String) -> String {\n\
                          let mut n = 0\n\
                          while true { n += 1 }\n\
                          input\n\
                      }\n";
        for _ in 0..2 {
            assert!(
                expand(script, "")
                    .unwrap_err()
                    .starts_with("component failed")
            );
        }
    }

    /// Times repeated expansion of the deploy-flow component with and without the cache.
    /// Run with `cargo test --release components::tests::measure_repeated_expansion -- --ignored --nocapture`.
    #[test]
    #[ignore = "timing measurement"]
    fn measure_repeated_expansion() {
        use std::time::Instant;
        const RUNS: u32 = 200;
        let start = Instant::now();
        for _ in 0..RUNS {
            clear_cache();
            expand(DEPLOY_SCRIPT, DEPLOY_INPUT).unwrap();
        }
        let cold = start.elapsed() / RUNS;
        expand(DEPLOY_SCRIPT, DEPLOY_INPUT).unwrap();
        let start = Instant::now();
        for _ in 0..RUNS {
            expand(DEPLOY_SCRIPT, DEPLOY_INPUT).unwrap();
        }
        let warm = start.elapsed() / RUNS;
        println!("deploy-flow expand: compile every call {cold:?}, cached program {warm:?}");
    }
}
