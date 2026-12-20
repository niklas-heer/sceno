//! Self-documentation (`sceno docs`) and starter files (`sceno init`).
//!
//! All topics render from one data file, `rust/handbook/handbook.json`, plus
//! the shape and icon lists the parser defines. Output matches the Go CLI:
//! the same JSON fields, field order and escaping, and the same Markdown.
//! Edit the data file to change documentation; each topic picks it up.
mod data;
mod docs;
mod init;

/// Runs `docs` or `init` and returns everything for standard output,
/// including the trailing newline. Errors are messages for standard error;
/// the caller exits with status 2. Aliases are resolved by the caller.
pub fn run(command: &str, args: Vec<String>, version: &str) -> Result<String, String> {
    match command {
        "docs" => docs::run(&args, version),
        "init" => init::run(&args),
        _ => Err(format!("handbook: unsupported command {command:?}")),
    }
}

#[cfg(test)]
mod tests;
