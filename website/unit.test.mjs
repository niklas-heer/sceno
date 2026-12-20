// Run after the build. Compares the demo's results with the sceno command.
import assert from "node:assert/strict";
import { execFile, execFileSync, spawnSync } from "node:child_process";
import { existsSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { availableParallelism, tmpdir } from "node:os";
import { join } from "node:path";
import test from "node:test";
import { fileURLToPath } from "node:url";
import { drawing, exported, nearest, noteLine, parse, problem, repairs, retext, source, step } from "./public/demo.js";
import worker from "./worker.mjs";

const at = (path) => fileURLToPath(new URL(path, import.meta.url));
const data = JSON.parse(readFileSync(at("dist/scenes.json"), "utf8"));
const keys = Object.keys(data.scenes);

test("every result matches the sceno command, and every repair leaves no error", { timeout: 300000 }, async () => {
  const folder = mkdtempSync(join(tmpdir(), "sceno-site-"));
  const sceno = at("../rust/target/release/sceno");
  const run = (...args) =>
    new Promise((done, fail) => {
      const child = execFile(sceno, args, { maxBuffer: 1e8 }, (error, stdout) =>
        // Validation exits with an error code when it finds problems.
        stdout || !error ? done(stdout) : fail(error),
      );
      child.stdin.end();
    });
  try {
    execFileSync("cargo", ["build", "--release", "--locked", "--manifest-path", "rust/Cargo.toml", "--bin", "sceno"], { cwd: at("..") });
    const fonts = ["Regular", "Medium", "SemiBold", "Bold"].map((w) => readFileSync(at(`dist/fonts/Inter-${w}.ttf`)).toString("base64"));
    const queue = [...keys.entries()];
    let drawings = 0;
    const check = async () => {
      for (let next; (next = queue.pop()); ) {
        const [i, key] = next;
        const scene = data.scenes[key];
        const file = join(folder, `${i}.kdl`);
        writeFileSync(file, source(data, key).join("\n") + "\n");
        const report = JSON.parse(await run("validate", "-i", file, "--json"));
        assert.equal(scene.ok, report.ok, key);
        assert.deepEqual(scene.errors, report.errors ?? [], key);
        assert.deepEqual(scene.warnings, (report.warnings ?? []).map(({ code, message }) => ({ code, message })), key);
        for (const repair of scene.repairs.filter((r) => r.ok)) assert.equal(data.scenes[repair.to].ok, true, repair.to);
        if (scene.ok && (key === data.start || i % 12 === 0)) {
          const svg = join(folder, `${i}.svg`);
          await run("render", "-i", file, "-o", svg, "--format", "svg");
          assert.ok(readFileSync(svg, "utf8") === exported(data, key, fonts), `The download differs for ${key}`);
          rmSync(svg);
          drawings++;
        }
      }
    };
    await Promise.all(Array.from({ length: availableParallelism() }, check));
    assert.ok(drawings > 5);
  } finally {
    rmSync(folder, { recursive: true, force: true });
  }
});

test("every move and text change leads to a known result", () => {
  for (const key of keys) {
    for (const [dx, dy] of [[1, 0], [-1, 0], [0, 1], [0, -1]]) {
      const to = step(data, key, dx, dy);
      assert.ok(to in data.scenes, `${key} to ${to}`);
      const [, x, y] = parse(key);
      const [, x2, y2] = parse(to);
      if (dx && x >= data.x[0] && x <= data.x[1]) assert.ok((x2 - x) * dx >= 0, `${key} to ${to}`);
      if (dy && y >= data.y[0] && y <= data.y[1]) assert.ok((y2 - y) * dy >= 0, `${key} to ${to}`);
    }
    for (const text of [0, 1]) assert.ok(retext(data, key, text) in data.scenes);
    assert.ok(nearest(data, key, -999, 9999) in data.scenes);
  }
  assert.equal(step(data, data.start, -1, 0), "0,240,96");
});

test("a repair changes one line, and messages name the shape", () => {
  const key = "0,264,240";
  const scene = data.scenes[key];
  assert.equal(problem(scene.errors[0], data.clearance), "The note overlaps Orders by 116 × 48 px.");
  const [first, second] = repairs(scene);
  assert.deepEqual([first.to, second.to], ["0,264,172", "0,412,240"]);
  const before = source(data, key);
  const after = source(data, first.to);
  assert.deepEqual(before.flatMap((line, i) => (line === after[i] ? [] : [i])), [noteLine(data)]);
  for (const k of keys)
    for (const issue of data.scenes[k].errors) assert.doesNotMatch(problem(issue, data.clearance), /undefined|NaN/);
  // The page's security policy blocks inline styles.
  for (const k of keys) assert.doesNotMatch(drawing(data, k), /<style| style=|<script|\{\{/);
});

test("only fixed, empty, same-origin POSTs reach the private counters", async () => {
  const origin = "https://sceno.nheer.io";
  const calls = [];
  const limits = [];
  const env = {
    COUNTERS: { record: async (action) => calls.push(action) > 0 },
    EVENT_LIMIT: { limit: async ({ key }) => ({ success: limits.push(key) > 0 }) },
  };
  const send = async (action, headers = {}, options = {}) =>
    (
      await worker.fetch(
        new Request((options.origin ?? origin) + "/_events/" + action, {
          method: "POST",
          headers: { Origin: origin, "Sec-Fetch-Site": "same-origin", "X-Site-Event": "1", ...headers },
          ...options,
        }),
        env,
      )
    ).status;
  for (const headers of [
    { DNT: "1" },
    { "Sec-GPC": "1" },
    { Origin: "https://example.org" },
    { "Sec-Fetch-Site": "same-site" },
    { "User-Agent": "HeadlessChrome" },
    { "User-Agent": "Googlebot/2.1" },
    { "X-Site-Event": "0" },
  ])
    assert.equal(await send("view", headers), 204);
  assert.equal(await send("edit", {}, { body: "private text" }), 204);
  assert.equal(await send("view", {}, { origin: "https://sceno.example.workers.dev" }), 204);
  assert.equal(await send("view?task=test"), 404);
  for (const action of ["other", "edit/1", "", "constructor"]) assert.equal(await send(action), 404);
  assert.equal(await send("view", {}, { method: "GET" }), 405);
  assert.deepEqual([calls, limits], [[], []]);
  const actions = ["view", "edit", "repair", "undo", "export", "install", "github"];
  for (const action of actions) assert.equal(await send(action), 204);
  assert.deepEqual([calls, limits], [actions, actions]);
  env.EVENT_LIMIT.limit = async () => ({ success: false });
  assert.equal(await send("view"), 204);
  assert.deepEqual(calls, actions);
  env.EVENT_LIMIT.limit = async () => {
    throw Error("unavailable");
  };
  assert.equal(await send("view"), 503);
});

test("the production configuration needs a Worker name and keeps it out of Git", () => {
  const file = at(".wrangler/production.json");
  const kept = existsSync(file) ? readFileSync(file) : null;
  const configure = (name) => spawnSync(process.execPath, [at("config.mjs")], { env: { ...process.env, COUNTER_SERVICE: name } }).status;
  try {
    assert.notEqual(configure(""), 0);
    assert.notEqual(configure("https://example.org"), 0);
    assert.equal(configure("example-counters"), 0);
    const config = JSON.parse(readFileSync(file, "utf8"));
    assert.deepEqual(config.services, [{ binding: "COUNTERS", service: "example-counters", entrypoint: "ScenoMetrics" }]);
    assert.equal(config.name, "sceno");
    assert.equal(config.main, "../worker.mjs");
    assert.equal(config.assets.directory, "../dist");
    assert.deepEqual(config.ratelimits, [{ name: "EVENT_LIMIT", namespace_id: "16122051", simple: { limit: 120, period: 60 } }]);
    assert.deepEqual([config.workers_dev, config.preview_urls], [false, false]);
    assert.deepEqual(config.routes, [{ pattern: "sceno.nheer.io", custom_domain: true }]);
    assert.equal(spawnSync("git", ["check-ignore", "-q", file], { cwd: at("..") }).status, 0);
  } finally {
    if (kept) writeFileSync(file, kept, { mode: 0o600 });
    else rmSync(file, { force: true });
  }
});
