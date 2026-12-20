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

use morrow::{CompileLimits, CompileOptions, HostValue, Limits, SourceSet, TypeRef};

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
}
