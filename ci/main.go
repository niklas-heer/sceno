// Sceno CI/CD pipeline — run locally with: dagger call ci
//
// The pipeline builds and tests the native Rust sceno in rust/. It does not
// build or run the Go implementation.
package main

import (
	"context"
	"fmt"
	"strings"

	"dagger/sceno/internal/dagger"
)

type Sceno struct{}

// Test runs the preview state tests and checks the Rust crate.
func (m *Sceno) Test(
	ctx context.Context,
	// +optional
	// +defaultPath="/"
	// +ignore=[".git",".env",".env.*",".wrangler","website/.wrangler","output","dist","rust/target","website/node_modules","website/dist","sceno"]
	source *dagger.Directory,
) (string, error) {
	ui, err := dag.Container().From("node:22-bookworm-slim").
		WithDirectory("/web", source.Directory("internal/preview/web")).
		WithWorkdir("/web").
		WithExec([]string{"node", "--test", "state.test.cjs"}).Stdout(ctx)
	if err != nil {
		return "", fmt.Errorf("preview state: %w", err)
	}
	ctr := rustBase(source).
		WithExec([]string{"cargo", "fmt", "--manifest-path", "rust/Cargo.toml", "--check"}).
		WithExec([]string{"cargo", "clippy", "--manifest-path", "rust/Cargo.toml", "--locked", "--all-features", "--all-targets", "--", "-D", "warnings"}).
		WithExec([]string{"cargo", "test", "--manifest-path", "rust/Cargo.toml", "--locked", "--all-features"})
	native, err := ctr.Stdout(ctx)
	return ui + "\n" + native, err
}

// Smoke builds the native CLI, smoke-tests it and verifies the full KDL corpus.
func (m *Sceno) Smoke(
	ctx context.Context,
	// +optional
	// +defaultPath="/"
	// +ignore=[".git",".env",".env.*",".wrangler","website/.wrangler","output","dist","rust/target","website/node_modules","website/dist","sceno"]
	source *dagger.Directory,
	// Git commit SHA (shortened to seven characters)
	// +optional
	commit string,
	// Build timestamp (RFC3339)
	// +optional
	builtAt string,
) (string, error) {
	ctr := withBuildInfo(rustBase(source), commit, builtAt).
		WithExec([]string{"bash", "-ec", buildCommand + `
mkdir -p rust/target/release
cp /cargo-target/release/sceno rust/target/release/sceno
ci/smoke.sh rust/target/release/sceno
SCENO_BIN=rust/target/release/sceno SCENO_VERIFY_OUT=/tmp/sceno-corpus ./scripts/verify-corpus.sh
echo "smoke ok"
`})
	return ctr.Stdout(ctx)
}

// LintScripts syntax-checks the shell scripts in scripts/ and ci/.
func (m *Sceno) LintScripts(
	ctx context.Context,
	// +optional
	// +defaultPath="/"
	// +ignore=[".git",".env",".env.*",".wrangler","website/.wrangler","output","dist","rust/target","website/node_modules","website/dist","sceno"]
	source *dagger.Directory,
) (string, error) {
	return lintScripts(source).Stdout(ctx)
}

// Build compiles a static Linux sceno for one Rust target triple.
func (m *Sceno) Build(
	ctx context.Context,
	// +optional
	// +defaultPath="/"
	// +ignore=[".git",".env",".env.*",".wrangler","website/.wrangler","output","dist","rust/target","website/node_modules","website/dist","sceno"]
	source *dagger.Directory,
	// x86_64-unknown-linux-musl or aarch64-unknown-linux-musl
	// +optional
	// +default="x86_64-unknown-linux-musl"
	target string,
	// +optional
	commit string,
	// +optional
	builtAt string,
) (*dagger.File, error) {
	known := false
	for _, t := range linuxTargets {
		known = known || t.Target == target
	}
	if !known {
		return nil, fmt.Errorf("unsupported target %q: macOS builds run on native runners through ci/package.sh", target)
	}
	ctr := buildTarget(withBuildInfo(rustBase(source), commit, builtAt), target, "/out/sceno")
	if _, err := ctr.Sync(ctx); err != nil {
		return nil, err
	}
	return ctr.File("/out/sceno"), nil
}

// BuildAll compiles static Linux binaries for amd64 and arm64.
func (m *Sceno) BuildAll(
	ctx context.Context,
	// +optional
	// +defaultPath="/"
	// +ignore=[".git",".env",".env.*",".wrangler","website/.wrangler","output","dist","rust/target","website/node_modules","website/dist","sceno"]
	source *dagger.Directory,
	// +optional
	commit string,
	// +optional
	builtAt string,
) (*dagger.Directory, error) {
	dir := dag.Directory()
	for _, t := range linuxTargets {
		file, err := m.Build(ctx, source, t.Target, commit, builtAt)
		if err != nil {
			return nil, fmt.Errorf("build %s: %w", t.Target, err)
		}
		dir = dir.WithFile(t.Name, file)
	}
	return dir, nil
}

// Ci runs the full continuous integration pipeline (test, smoke, scripts, Linux cross-builds).
func (m *Sceno) Ci(
	ctx context.Context,
	// +optional
	// +defaultPath="/"
	// +ignore=[".git",".env",".env.*",".wrangler","website/.wrangler","output","dist","rust/target","website/node_modules","website/dist","sceno"]
	source *dagger.Directory,
	// +optional
	commit string,
	// +optional
	builtAt string,
) (string, error) {
	var b strings.Builder

	testOut, err := m.Test(ctx, source)
	if err != nil {
		return "", fmt.Errorf("test: %w", err)
	}
	b.WriteString("== test ==\n")
	b.WriteString(testOut)

	smokeOut, err := m.Smoke(ctx, source, commit, builtAt)
	if err != nil {
		return "", fmt.Errorf("smoke: %w", err)
	}
	b.WriteString("\n== smoke ==\n")
	b.WriteString(smokeOut)

	lintOut, err := m.LintScripts(ctx, source)
	if err != nil {
		return "", fmt.Errorf("lint-scripts: %w", err)
	}
	b.WriteString("\n== lint-scripts ==\n")
	b.WriteString(lintOut)

	if _, err := m.BuildAll(ctx, source, commit, builtAt); err != nil {
		return "", fmt.Errorf("build-all: %w", err)
	}
	b.WriteString("\n== build-all ==\nLinux amd64 and arm64 binaries built\n")
	b.WriteString("\nci ok\n")
	return b.String(), nil
}

// ReleaseCheck verifies that the tag matches VERSION, then runs test, smoke and script checks.
func (m *Sceno) ReleaseCheck(
	ctx context.Context,
	// +optional
	// +defaultPath="/"
	// +ignore=[".git",".env",".env.*",".wrangler","website/.wrangler","output","dist","rust/target","website/node_modules","website/dist","sceno"]
	source *dagger.Directory,
	// Release tag, e.g. v0.1.0
	// +required
	tag string,
	// +optional
	commit string,
	// +optional
	builtAt string,
) (string, error) {
	version := strings.TrimPrefix(strings.TrimSpace(tag), "v")
	if version == "" {
		return "", fmt.Errorf("tag is required (e.g. v0.1.0)")
	}
	verify := lintScripts(source).
		WithExec([]string{"bash", "-ec", readVersionScript() + fmt.Sprintf(`
if [ "%s" != "$VERSION" ]; then
  echo "tag v%s does not match VERSION file ($VERSION)" >&2
  exit 1
fi
echo "release version: $VERSION"
`, version, version)})
	out, err := verify.Stdout(ctx)
	if err != nil {
		return "", err
	}
	if _, err := m.Test(ctx, source); err != nil {
		return "", fmt.Errorf("test: %w", err)
	}
	smokeOut, err := m.Smoke(ctx, source, commit, builtAt)
	if err != nil {
		return "", fmt.Errorf("smoke: %w", err)
	}
	return out + smokeOut + "release check ok\n", nil
}

// Release runs ReleaseCheck and returns the Linux release archives with
// SHA256SUMS and install.sh. GitHub Actions builds all four archives,
// macOS included, on native runners; use this for a local Linux dist.
func (m *Sceno) Release(
	ctx context.Context,
	// +optional
	// +defaultPath="/"
	// +ignore=[".git",".env",".env.*",".wrangler","website/.wrangler","output","dist","rust/target","website/node_modules","website/dist","sceno"]
	source *dagger.Directory,
	// Release tag, e.g. v0.1.0
	// +required
	tag string,
	// +optional
	commit string,
	// +optional
	builtAt string,
) (*dagger.Directory, error) {
	if _, err := m.ReleaseCheck(ctx, source, tag, commit, builtAt); err != nil {
		return nil, err
	}
	ctr := withBuildInfo(rustBase(source), commit, builtAt)
	for _, t := range linuxTargets {
		ctr = buildTarget(ctr, t.Target, "/stage/"+t.Target+"/sceno").
			WithExec([]string{"bash", "-ec", fmt.Sprintf(`
cd /stage/%s
cp /src/LICENSE /src/README.md .
cp /src/scripts/install.sh install.sh
chmod 755 sceno install.sh
mkdir -p /dist
tar -czf /dist/%s sceno LICENSE README.md install.sh
`, t.Target, t.Archive)})
	}
	ctr = ctr.WithExec([]string{"bash", "-ec", `
cd /dist
sha256sum *.tar.gz > SHA256SUMS
cp /src/scripts/install.sh install.sh
cat SHA256SUMS
`})
	if _, err := ctr.Sync(ctx); err != nil {
		return nil, err
	}
	return ctr.Directory("/dist"), nil
}
