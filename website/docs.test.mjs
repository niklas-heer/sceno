// Run after the build. Checks the built docs without a browser.
// SITE_DIST points the test at another built folder, such as a fixture.
import assert from "node:assert/strict";
import { execFileSync, spawnSync } from "node:child_process";
import { existsSync, readdirSync, readFileSync, statSync } from "node:fs";
import { dirname, join, relative, resolve, sep } from "node:path";
import test from "node:test";
import { fileURLToPath } from "node:url";

const at = (path) => fileURLToPath(new URL(path, import.meta.url));
const dist = resolve(process.env.SITE_DIST ?? at("dist"));

const walk = (dir) =>
  readdirSync(dir, { withFileTypes: true }).flatMap((entry) =>
    entry.isDirectory() ? walk(join(dir, entry.name)) : entry.name === "index.html" ? [join(dir, entry.name)] : [],
  );
const docs = existsSync(join(dist, "docs")) ? walk(join(dist, "docs")) : [];
const pages = [join(dist, "index.html"), ...docs];
const html = new Map(pages.filter((p) => existsSync(p)).map((p) => [p, readFileSync(p, "utf8")]));
// The site path of a page, such as /docs/spec/.
const url = (file) =>
  "/" +
  relative(dist, dirname(file))
    .split(sep)
    .filter(Boolean)
    .map((s) => s + "/")
    .join("");

const entities = { amp: "&", lt: "<", gt: ">", quot: '"', apos: "'", nbsp: "\u00a0" };
const decode = (text) =>
  text.replace(/&(#x[0-9a-f]+|#\d+|[a-z]+);/gi, (whole, name) =>
    name[0] === "#"
      ? String.fromCodePoint(
          name[1].toLowerCase() === "x" ? parseInt(name.slice(2), 16) : parseInt(name.slice(1), 10),
        )
      : (entities[name.toLowerCase()] ?? whole),
  );
const attr = (tag, name) => {
  const match = tag.match(new RegExp(`\\s${name}\\s*=\\s*(?:"([^"]*)"|'([^']*)'|([^\\s>]+))`, "i"));
  return match && decode(match[1] ?? match[2] ?? match[3]);
};
const tags = (text, name) => text.match(new RegExp(`<${name}\\b[^>]*>`, "gi")) ?? [];
// Drops SVG elements, whose IDs repeat across inline drawings.
const withoutSvg = (text) => {
  let out = "";
  let depth = 0;
  for (const part of text.split(/(<\/?svg\b[^>]*>)/i)) {
    if (/^<svg\b/i.test(part)) depth += part.endsWith("/>") ? 0 : 1;
    else if (/^<\/svg/i.test(part)) depth = Math.max(0, depth - 1);
    else if (!depth) out += part;
  }
  return out;
};
const ids = (text) =>
  new Set(
    tags(text, "[a-z][\\w-]*").flatMap((t) => [attr(t, "id"), /^<a\b/i.test(t) && attr(t, "name")].filter(Boolean)),
  );

// Maps a site path to its built file, or null.
const target = (path) => {
  const file = join(dist, decodeURIComponent(path));
  if (!file.startsWith(dist)) return null;
  if (path.endsWith("/")) return existsSync(join(file, "index.html")) ? join(file, "index.html") : null;
  if (!existsSync(file)) return null;
  return statSync(file).isDirectory()
    ? existsSync(join(file, "index.html"))
      ? join(file, "index.html")
      : null
    : file;
};

test("the site has at least six docs pages", () => {
  assert.ok(html.has(join(dist, "index.html")), `${join(dist, "index.html")} is missing; build the site first`);
  assert.ok(docs.length >= 6, `found ${docs.length} docs pages in ${join(dist, "docs")}`);
});

test("IDs outside drawings are unique, and every internal link reaches a page and its fragment", () => {
  const problems = [];
  for (const [file, text] of html) {
    const seen = new Set();
    for (const tag of tags(withoutSvg(text), "[a-z][\\w-]*")) {
      const id = attr(tag, "id");
      if (id && seen.has(id)) problems.push(`${url(file)} repeats id "${id}"`);
      if (id) seen.add(id);
    }
    for (const tag of tags(text, "a")) {
      const href = attr(tag, "href");
      if (href == null || /^[a-z][a-z\d+.-]*:|^\/\//i.test(href)) continue;
      const link = new URL(href, "https://site.invalid" + url(file));
      const page = link.pathname === url(file) ? file : target(link.pathname);
      if (!page) {
        problems.push(`${url(file)} links to missing ${href}`);
        continue;
      }
      const fragment = decodeURIComponent(link.hash.slice(1));
      if (fragment && page.endsWith(".html") && !ids(readFileSync(page, "utf8")).has(fragment))
        problems.push(`${url(file)} links to missing fragment ${href}`);
    }
  }
  assert.deepEqual(problems, []);
});

test("every KDL example in the docs passes sceno validate", { timeout: 300000 }, () => {
  const examples = [];
  for (const file of docs)
    for (const [, open, body] of html.get(file).matchAll(/(<pre\b[^>]*>)([\s\S]*?)<\/pre>/gi))
      if (/\sdata-kdl\b/i.test(open)) examples.push([url(file), decode(body.replace(/<[^>]*>/g, ""))]);
  assert.ok(examples.length >= 3, `found ${examples.length} <pre data-kdl> examples`);
  execFileSync("cargo", ["build", "--release", "--locked", "--manifest-path", "rust/Cargo.toml", "--bin", "sceno"], {
    cwd: at(".."),
  });
  const sceno = at("../rust/target/release/sceno");
  for (const [page, source] of examples) {
    const run = spawnSync(sceno, ["validate", "-i", "-", "--json"], {
      input: source,
      encoding: "utf8",
      maxBuffer: 1e8,
    });
    const report = JSON.parse(run.stdout);
    assert.ok(report.ok, `${page}: ${JSON.stringify(report.errors)}\n${source}`);
  }
});

test("the Studio and walkthrough pages ship with their resources", () => {
  for (const page of ["studio", "walkthrough"]) {
    const file = join(dist, page, "index.html");
    assert.ok(existsSync(file), `${file} is missing`);
    const text = readFileSync(file, "utf8");
    const resources = [
      ...tags(text, "script").map((t) => attr(t, "src")),
      ...tags(text, "link").map((t) => attr(t, "href")),
    ].filter((ref) => ref && !/^[a-z][a-z\d+.-]*:|^\/\//i.test(ref));
    assert.ok(resources.length > 0 || /<script\b[^>]*>[^<]/i.test(text), `/${page}/ loads no script`);
    for (const ref of resources) {
      const found = target(new URL(ref, `https://site.invalid/${page}/`).pathname);
      assert.ok(found && statSync(found).size > 0, `/${page}/ loads missing or empty ${ref}`);
    }
  }
});
