// Build the static site in website/dist. Sceno itself calculates the demo's
// results, so the page always shows what the checked-out version does.
import { execFileSync } from "node:child_process";
import { cpSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { drawing } from "./public/demo.js";

const at = (path) => fileURLToPath(new URL(path, import.meta.url));
const root = at("..");
const version = readFileSync(at("../internal/version/VERSION"), "utf8").trim();
const data = JSON.parse(
  execFileSync("cargo", ["run", "--manifest-path", "rust/Cargo.toml", "--locked", "--release", "--example", "site"], {
    cwd: root,
    encoding: "utf8",
    maxBuffer: 64 * 1024 * 1024,
    stdio: ["ignore", "pipe", "inherit"],
  }),
);
// Two drawings share the page, so the starter needs its own filter and marker.
const starter = data.starter
  .replace(/\b(id="|url\(#)(shadow|arrow)\b/g, "$1starter-$2")
  .replace("<svg ", '<svg role="img" aria-label="Service architecture: a client calls an API gateway, which calls an application with a database, a job queue and a worker." ');
delete data.starter;

const out = at("dist");
rmSync(out, { recursive: true, force: true });
cpSync(at("public"), out, { recursive: true });
// An exported SVG embeds these full fonts. The page itself uses small subsets.
for (const weight of ["Regular", "Medium", "SemiBold", "Bold"])
  cpSync(at(`../internal/fonts/data/Inter-${weight}.ttf`), `${out}/fonts/Inter-${weight}.ttf`);
cpSync(at("../internal/fonts/data/LICENSE.txt"), `${out}/fonts/Inter-OFL.txt`);
writeFileSync(`${out}/scenes.json`, JSON.stringify(data));
const values = { version, starter, drawing: drawing(data, data.start), results: String(Object.keys(data.scenes).length) };
writeFileSync(
  `${out}/index.html`,
  readFileSync(`${out}/index.html`, "utf8").replace(/\{\{(\w+)\}\}/g, (_, name) => {
    if (!(name in values)) throw Error(`Nothing fills {{${name}}}`);
    return values[name];
  }),
);
console.log(`Built the website for Sceno ${version} with ${values.results} demo results in website/dist`);
