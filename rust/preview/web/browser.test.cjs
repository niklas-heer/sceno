// Run with mask test-preview after installing the website's Playwright tools.
const assert = require("node:assert/strict");
const { spawn } = require("node:child_process");
const { createInterface } = require("node:readline");
const fs = require("node:fs/promises");
const os = require("node:os");
const path = require("node:path");
const { createRequire } = require("node:module");
const { test } = require("node:test");
const website = createRequire(path.resolve("website/browser.test.cjs"));
const { chromium } = website("playwright");

test("preview a deck, edit, verify alternative repairs, undo and recover a draft", { timeout: 30000 }, async (t) => {
  const dir = await fs.mkdtemp(path.join(os.tmpdir(), "sceno-browser-"));
  const file = path.join(dir, "slides.kdl");
  const original = await fs.readFile("examples/slides-demo.kdl", "utf8");
  await fs.writeFile(file, original);
  const server = spawn(process.env.SCENO_BIN || "./sceno", ["preview", file, "--no-open"]);
  t.after(async () => {
    server.kill();
    await fs.rm(dir, { recursive: true, force: true });
  });
  let url;
  for await (const line of createInterface({ input: server.stdout })) {
    url = line.match(/http:\/\/\S+/)?.[0];
    if (url) break;
  }
  assert.ok(url, "Preview exited before reporting its address");
  const browser = await chromium.launch();
  t.after(() => browser.close());
  const page = await browser.newPage();
  const errors = [];
  let snapshots = 0;
  page.setDefaultTimeout(5000);
  page.on("pageerror", error => errors.push(error.message));
  page.on("request", r => { if (new URL(r.url()).pathname === "/api/state") snapshots++; });
  await page.goto(url);
  const target = page.getByRole("button", { name: "Inspect Developers" });
  await target.waitFor();
  await page.evaluate(await fs.readFile(website.resolve("axe-core/axe.min.js"), "utf8"));
  async function checkAccessibility() {
    const problems = await page.evaluate(async () => (await window.axe.run()).violations.map(v => [v.id, v.nodes.map(n => n.target)]));
    assert.deepEqual(problems, []);
  }
  await checkAccessibility();
  const whole = await target.boundingBox();
  await page.click("#zoom-content");
  assert.ok((await target.boundingBox()).width > whole.width * 1.5);
  await page.click("#zoom-fit");
  assert.ok(Math.abs((await target.boundingBox()).width - whole.width) < 1);
  await target.press("Enter");
  assert.ok(await target.evaluate(el => el === document.activeElement));
  assert.match(await page.textContent("#selection-spacing"), /Space to nearby shapes/);
  await page.click("#selection-source");
  const editor = page.locator("#source-editor");
  assert.match(await editor.evaluate(el => el.value.slice(el.selectionStart, el.selectionEnd)), /shape actor devs/);
  await page.uncheck("#wrap-lines");
  assert.equal(await editor.evaluate(el => getComputedStyle(el).whiteSpace), "pre");
  await page.check("#wrap-lines");
  assert.equal(await editor.inputValue(), original);
  assert.equal(snapshots, 1);
  await page.click("#insights-tab");
  await page.click("#slide-tabs button:nth-child(2)");
  await page.click("#export-toggle");
  const download = page.waitForEvent("download");
  await page.click('[data-export="html"]');
  const html = await fs.readFile(await (await download).path(), "utf8");
  assert.ok(html.includes("Self-service flow") && !html.includes("Who uses it") && html.includes("data:font/ttf;base64,"));

  await page.click("#export-toggle");
  if (await page.locator('[data-export="walkthrough"]').isVisible()) {
    const walkthrough = page.waitForEvent("download");
    await page.click('[data-export="walkthrough"]');
    const player = await fs.readFile(await (await walkthrough).path(), "utf8");
    assert.equal(player.match(/<template data-title=/g)?.length, 3);
    await page.click("#export-toggle");
  }
  const presentation = page.waitForEvent("download");
  await page.click('[data-export="slides"]');
  const deck = await browser.newPage({ viewport: { width: 1440, height: 600 }, reducedMotion: "reduce" });
  await deck.setContent(await fs.readFile(await (await presentation).path(), "utf8"));
  const frame = await deck.locator(".slide-inner").first().boundingBox();
  assert.ok(frame.y >= 0 && frame.y + frame.height < (await deck.locator("nav").boundingBox()).y);
  await deck.keyboard.press("End");
  assert.equal(await deck.textContent("#position"), "3 / 3");
  await deck.locator("#prev").press("Space");
  assert.equal(await deck.textContent("#position"), "2 / 3");
  await deck.keyboard.press("Home");
  await deck.emulateMedia({ reducedMotion: "no-preference" });
  await deck.keyboard.press("ArrowRight");
  await deck.waitForFunction(() => document.getElementById("deck").scrollTop > 0);
  // Chromium can deliver a cancelled animation's scrollend during the next one.
  await deck.evaluate(() => document.getElementById("deck").dispatchEvent(new Event("scrollend")));
  await deck.keyboard.press("ArrowRight");
  assert.equal(await deck.textContent("#position"), "3 / 3");
  await deck.waitForFunction(() => {
    const viewport = document.getElementById("deck");
    return viewport.scrollTop === viewport.clientHeight * 2;
  });
  await deck.evaluate(() => document.getElementById("deck").scrollTo({ top: 0, behavior: "instant" }));
  await deck.waitForFunction(() => document.getElementById("position").textContent === "1 / 3");
  await deck.setViewportSize({ width: 360, height: 740 });
  assert.ok(await deck.evaluate(() => document.getElementById("deck").scrollWidth <= innerWidth));
  await deck.close();

  const collision = `diagram layout=free gap=20 {
  slide "First" {
    shape box a "A" x=0 y=150 w=100 h=80
  }
  slide "Second" {
    shape box a "A" x=0 y=150 w=100 h=80
    shape box b "B" x=60 y=150 w=100 h=80
  }
}
`;
  await page.click("#slide-tabs button:first-child");
  await page.click("#source-tab");
  const relative = await fs.readFile("examples/relative-placement.kdl", "utf8");
  for (const direction of ["below", "rightOf"]) {
    const source = relative.replace("below=worker", direction + "=worker");
    await editor.fill(source);
    await editor.press("Control+s");
    await page.waitForSelector("#export-toggle:enabled");
    // Measure both shapes in one frame. Saving schedules a fit-to-canvas
    // transform that can run between separate boundingBox calls.
    await page.waitForFunction(side => {
      const worker = document.querySelector('[aria-label="Inspect Worker"]')?.getBoundingClientRect();
      const db = document.querySelector('[aria-label="Inspect Database"]')?.getBoundingClientRect();
      return worker && db && (side === "below" ? db.top > worker.bottom : db.left > worker.right);
    }, direction);
    assert.equal(await fs.readFile(file, "utf8"), source);
  }

  await editor.fill(collision);
  assert.ok(await page.isDisabled("#export-toggle"));
  await editor.press("Control+s");
  await page.waitForSelector("#preview-error");
  assert.equal(await page.locator(".hit-target").count(), 0);
  assert.ok(await page.isVisible("#canvas-content.stale svg"));
  await page.click("#insights-tab");
  await page.click("#show-blocker");
  assert.equal(await page.textContent("#slide-title"), "Second");
  await page.locator(".review-repair").first().click();
  await page.waitForSelector("#repair-options:enabled");
  assert.equal(await page.locator("#repair-options option").count(), 2);
  const first = await page.textContent("#diff-after");
  await page.selectOption("#repair-options", { index: 1 });
  await page.waitForSelector("#repair-options:enabled");
  assert.notEqual(await page.textContent("#diff-after"), first);
  assert.equal(await fs.readFile(file, "utf8"), collision);
  await page.click("#apply-repair");
  await page.waitForSelector("#export-toggle:enabled");
  assert.match(await fs.readFile(file, "utf8"), /x=60 y=(?!150)/);
  await page.click("#undo-repair");
  await page.waitForSelector("#preview-error");
  assert.equal(await fs.readFile(file, "utf8"), collision);

  await page.click("#source-tab");
  await editor.fill("unfinished draft");
  await fs.writeFile(file, original);
  await page.waitForSelector("#source-conflict");
  assert.equal(await editor.inputValue(), "unfinished draft");
  assert.ok(await page.isDisabled("#save-source"));
  await page.click("#reload-source");
  assert.equal(await editor.inputValue(), original);
  // Pause one save response while the user continues editing mid-line.
  const pending = Promise.withResolvers();
  await page.route("**/api/source", route => pending.resolve(route), { times: 1 });
  const submitted = original.replace("Developers", "Engineers");
  await editor.fill(submitted);
  await editor.press("Control+s");
  const route = await pending.promise;
  await editor.evaluate(el => el.setSelectionRange(12, 12));
  await page.keyboard.insertText("x");
  await route.continue();
  await page.waitForSelector("#save-source:enabled");
  assert.equal(await editor.inputValue(), submitted.slice(0, 12) + "x" + submitted.slice(12));
  assert.equal(await editor.evaluate(el => el.selectionStart), 13);
  assert.equal(await fs.readFile(file, "utf8"), submitted);
  assert.ok(await page.isHidden("#source-conflict"));
  await page.setViewportSize({ width: 360, height: 740 });
  await page.click("#theme-toggle");
  for (const tab of ["#source-tab", "#insights-tab"]) {
    await page.click(tab);
    await checkAccessibility();
    if (tab === "#source-tab") assert.ok(await editor.evaluate(el => el.scrollWidth <= el.clientWidth));
    assert.ok(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth));
  }
  assert.deepEqual(errors, []);
});
