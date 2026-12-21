// Build the static site from the same binaries and templates people run locally.
import { execFileSync } from "node:child_process";
import { cpSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { drawing } from "./public/demo.js";
import { icon, origin, page, snippet } from "./layout.mjs";
import { handbook } from "./docs.mjs";

const at = (path) => fileURLToPath(new URL(path, import.meta.url));
const root = at("..");
const read = (file) => readFileSync(file, "utf8").trimEnd();
const out = at("dist");
const write = (path, text) => {
  const file = join(out, path);
  mkdirSync(join(file, ".."), { recursive: true });
  writeFileSync(file, text);
};
const run = (bin, args, input) =>
  execFileSync(bin, args, {
    cwd: root,
    encoding: "utf8",
    input,
    maxBuffer: 64 * 1024 * 1024,
    stdio: ["pipe", "pipe", "inherit"],
  });
const cli = (...args) => run(at("../rust/target/release/sceno"), args);
run("cargo", [
  "build",
  "--manifest-path",
  "rust/Cargo.toml",
  "--locked",
  "--release",
  "--bin",
  "sceno",
  "--example",
  "site",
]);
run(process.execPath, ["rust/web/build.mjs"]);
const generator = at("../rust/target/release/examples/site");
const data = JSON.parse(run(generator, []));
const guide = JSON.parse(cli("docs", "guide", "--json"));
const temp = mkdtempSync(join(tmpdir(), "sceno-web-"));
try {
  rmSync(out, { recursive: true, force: true });
  cpSync(at("public"), out, { recursive: true });
  for (const weight of ["Regular", "Medium", "SemiBold", "Bold"]) {
    for (const ext of ["ttf", "woff2"]) {
      const file = `Inter-${weight}.${ext}`;
      cpSync(at(`../rust/assets/fonts/${file}`), `${out}/fonts/${file}`);
    }
  }
  cpSync(at("../rust/assets/fonts/LICENSE.txt"), `${out}/fonts/Inter-OFL.txt`);
  write("studio/index.html", read(at("../rust/target/sceno-studio.html")));
  write("simulation/index.html", read(at("../rust/target/traffic.simulation.html")));
  const example = "rust/examples/worker-outage";
  const deck = cli("expand", "-i", example + ".mr", "--data", example + ".input");
  if (deck.trimEnd() !== read(at("../" + example + ".kdl"))) throw Error("Regenerate the worker outage example");
  cli("render", "-i", example + ".kdl", "-format", "walkthrough", "-o", join(temp, "outage"));
  write("walkthrough/index.html", read(join(temp, "outage.walkthrough.html")));

  function diagram(source, id, alt) {
    return run(generator, ["--svg"], source)
      .replace(/\b(id="|url\(#)(shadow|arrow)\b/g, `$1${id}-$2`)
      .replace("<svg ", `<svg role="img" aria-label="${alt}" `);
  }
  const scenes = [
    ["illustrated", "Illustrated", "Orders go from checkout through payment and storage to shipping and a dispatch email."],
    ["services", "Order processing", "The API sends jobs to the queue. A worker saves orders to the database."],
    ["approval", "Build pipeline", "A passing build goes to release. A failed build needs a fix."],
    ["events", "Event routing", "The event bus sends updates to the audit log, email and metrics services."],
  ].map(([id, label, alt]) => {
    const source = read(at(id === "illustrated" ? "../rust/examples/illustrated.kdl" : `scenes/${id}.kdl`));
    return { id, label, source, image: diagram(source, id, alt) };
  });
  const tabs = scenes
    .map(({ id, label }, i) => `<button data-example aria-pressed="${!i}" aria-controls="${id}">${label}</button>`)
    .join("");
  const examples = scenes
    .map(
      ({ id, label, source, image }, i) =>
        `<div class="sample" id="${id}" ${i ? "hidden" : ""}>
      ${snippet(source, id + ".kdl", true)}
      <figure class="canvas"><figcaption>Preview
        <a class="link" href="/studio/?example=${id}.kdl">Edit in Studio ${icon("open")}</a>
      </figcaption><div>${image}</div></figure>
    </div>`,
    )
    .join("");
  const starter = data.starter.replace(
    "<svg ",
    '<svg role="img" aria-label="A client calls an API with a database, job queue and worker." ',
  );
  delete data.starter;
  write("scenes.json", JSON.stringify(data));
  const values = {
    version: read(at("../rust/VERSION")),
    drawing: drawing(data, data.start),
    results: String(Object.keys(data.scenes).length),
    arrow: icon("arrow"),
    play: icon("play"),
    tabs,
    examples,
  };
  const body = read(at("public/index.html")).replace(/\{\{(\w+)\}\}/g, (_, key) => {
    if (!(key in values)) throw Error(`Missing ${key}`);
    return values[key];
  });
  write(
    "index.html",
    page({
      path: "/",
      title: "Sceno | Architecture diagrams from text",
      description:
        "Draw architecture diagrams from KDL. Edit in your browser, check for overlaps and share an interactive walkthrough or a slide deck.",
      body,
    }),
  );
  const paths = handbook({ guide, scenes, starter, diagram, write });
  const links = ["/", ...paths, "/studio/", "/walkthrough/", "/simulation/"].map((path) => `<url><loc>${origin}${path}</loc></url>`);
  write("sitemap.xml", `<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">${links.join("")}</urlset>`);
  console.log(`Built Studio, a walkthrough, ${paths.length} documentation pages and ${values.results} demo results.`);
} finally {
  rmSync(temp, { recursive: true, force: true });
}
