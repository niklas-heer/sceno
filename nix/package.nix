{
  lib,
  rustPlatform,
  versionCheckHook,
  # The flake passes these from its own revision so `sceno version` reports
  # them. Plain callPackage users get "unknown", as with an unstamped build.
  commit ? "unknown",
  buildDate ? "unknown",
}:

let
  root = ../.;
  # The crate in rust/ embeds files from the rest of the repository (fonts,
  # VERSION, starter templates and docs), so keep the whole tree minus build
  # output and the website's dependencies.
  excluded = [
    "rust/target"
    "output"
    "dist"
    "website/node_modules"
    "result"
  ];
in
rustPlatform.buildRustPackage {
  pname = "sceno";
  version = lib.trim (builtins.readFile ../internal/version/VERSION);

  src = lib.cleanSourceWith {
    src = lib.cleanSource root;
    filter =
      path: _type:
      let
        relative = lib.removePrefix (toString root + "/") (toString path);
      in
      !(builtins.elem relative excluded);
  };

  cargoRoot = "rust";
  buildAndTestSubdir = "rust";
  cargoLock.lockFile = ../rust/Cargo.lock;

  cargoBuildFlags = [
    "--all-features"
    "--bin"
    "sceno"
  ];

  env = {
    SCENO_COMMIT = commit;
    SCENO_BUILD_DATE = buildDate;
  };

  # CI runs the full suite; the package build only proves the binary starts.
  doCheck = false;
  doInstallCheck = true;
  nativeInstallCheckInputs = [ versionCheckHook ];
  versionCheckProgramArg = "version";

  meta = {
    description = "Declarative architecture diagrams in KDL";
    homepage = "https://github.com/niklas-heer/sceno";
    license = lib.licenses.mit;
    mainProgram = "sceno";
    platforms = lib.platforms.unix;
  };
}
