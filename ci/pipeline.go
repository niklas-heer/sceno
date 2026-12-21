package main

import (
	"fmt"
	"strings"

	"dagger/sceno/internal/dagger"
)

// rustImage pins the toolchain for tests, smoke runs and Linux builds. The
// release workflow installs the same version on its native runners.
const rustImage = "rust:1.100.1-bookworm"

// Dagger builds both static Linux binaries. GitHub Actions uses ci/package.sh
// to build and smoke-test each Linux and macOS archive on its own platform.
var linuxTargets = []struct {
	Target, Name, Archive string
}{
	{"x86_64-unknown-linux-musl", "sceno-linux-amd64", "sceno_linux_amd64.tar.gz"},
	{"aarch64-unknown-linux-musl", "sceno-linux-arm64", "sceno_linux_arm64.tar.gz"},
}

// buildCommand is the one native build command; --target is appended for
// cross builds.
const buildCommand = "cargo build --manifest-path rust/Cargo.toml --release --locked --all-features --bin sceno"

func repoSource(source *dagger.Directory) *dagger.Directory {
	return source.
		WithoutDirectory(".git").
		WithoutDirectory("dist").
		WithoutDirectory("output").
		WithoutDirectory("rust/target").
		WithoutDirectory("website/node_modules")
}

// rustBase is a Rust container with the repository at /src and shared Cargo
// caches. The target directory is a cache volume, so callers copy binaries
// out of it before returning them.
func rustBase(source *dagger.Directory) *dagger.Container {
	return dag.Container().
		From(rustImage).
		WithExec([]string{"rustup", "component", "add", "rustfmt", "clippy"}).
		WithMountedCache("/usr/local/cargo/registry", dag.CacheVolume("sceno-cargo-registry")).
		WithMountedCache("/usr/local/cargo/git", dag.CacheVolume("sceno-cargo-git")).
		WithMountedCache("/cargo-target", dag.CacheVolume("sceno-cargo-target")).
		WithEnvVariable("CARGO_TARGET_DIR", "/cargo-target").
		WithEnvVariable("CARGO_TERM_COLOR", "never").
		// aarch64 musl links with the bundled LLD, so no cross C toolchain is needed.
		WithEnvVariable("CARGO_TARGET_AARCH64_UNKNOWN_LINUX_MUSL_LINKER", "rust-lld").
		WithDirectory("/src", repoSource(source)).
		WithWorkdir("/src").
		WithExec([]string{"cargo", "fetch", "--locked", "--manifest-path", "rust/Cargo.toml"})
}

// withBuildInfo sets the variables the binary embeds through option_env!.
func withBuildInfo(ctr *dagger.Container, commit, builtAt string) *dagger.Container {
	return ctr.
		WithEnvVariable("SCENO_COMMIT", shortCommit(commit)).
		WithEnvVariable("SCENO_BUILD_DATE", buildDate(builtAt))
}

func shortCommit(commit string) string {
	commit = strings.TrimSpace(commit)
	if commit == "" {
		return "unknown"
	}
	if len(commit) > 7 {
		commit = commit[:7]
	}
	return commit
}

func buildDate(builtAt string) string {
	builtAt = strings.TrimSpace(builtAt)
	if builtAt == "" {
		return "unknown"
	}
	return builtAt
}

// buildTarget compiles sceno for one Linux musl target and copies it to path.
func buildTarget(ctr *dagger.Container, target, path string) *dagger.Container {
	return ctr.
		WithExec([]string{"rustup", "target", "add", target}).
		WithExec([]string{"bash", "-ec", fmt.Sprintf(`
%s --target %s
mkdir -p "$(dirname %s)"
cp /cargo-target/%s/release/sceno %s
test -s %s
`, buildCommand, target, path, target, path, path)})
}

func readVersionScript() string {
	return `VERSION=$(tr -d '[:space:]' < internal/version/VERSION)`
}

func lintScripts(source *dagger.Directory) *dagger.Container {
	return dag.Container().
		From("alpine:3.20").
		WithExec([]string{"apk", "add", "--no-cache", "bash"}).
		WithDirectory("/src", repoSource(source)).
		WithWorkdir("/src").
		WithExec([]string{"bash", "-ec", `for f in scripts/*.sh ci/*.sh; do bash -n "$f"; echo "ok $f"; done`})
}
