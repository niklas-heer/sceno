{
  lib,
  rustPlatform,
  versionCheckHook,
  # The flake passes these from its own revision so `sceno version` reports
  # them. Plain callPackage users get "unknown", as with an unstamped build.
  commit ? "unknown",
  buildDate ? "unknown",
}:

rustPlatform.buildRustPackage {
  pname = "sceno";
  version = lib.trim (builtins.readFile ../rust/VERSION);

  # The native CLI embeds everything it needs from the crate directory.
  src = lib.cleanSourceWith {
    src = lib.cleanSource ../rust;
    filter = path: _type: baseNameOf path != "target";
  };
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

  # The test suite and site generator also use ../examples and ../website.
  # CI runs those from the full checkout. This package checks the CLI alone.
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
