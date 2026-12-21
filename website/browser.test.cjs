// Run after the build. Pass --live to check the deployed site, or --shots DIR
// to save screenshots of the local one.
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const { chromium, webkit } = require("playwright");

const origin = "https://sceno.nheer.io";
const root = path.join(__dirname, "dist");
const live = process.argv.includes("--live");
const shots = process.argv.includes("--shots") ? process.argv[process.argv.indexOf("--shots") + 1] : null;
const policy = fs.readFileSync(path.join(__dirname, "public/_headers"), "utf8").match(/Content-Security-Policy: (.*)/)[1];
const types = {
  ".html": "text/html",
  ".css": "text/css",
  ".js": "text/javascript",
  ".json": "application/json",
  ".svg": "image/svg+xml",
  ".png": "image/png",
  ".webp": "image/webp",
  ".ttf": "font/ttf",
  ".woff2": "font/woff2",
};

async function open(browser, options = {}, address = "/") {
  const context = await browser.newContext({ reducedMotion: "reduce", ...options });
  const page = await context.newPage();
  page.errors = [];
  page.on("pageerror", (e) => page.errors.push(e.message));
  page.on("console", (m) => ["error", "warning"].includes(m.type()) && page.errors.push(m.text()));
  page.on("request", (r) => {
    const url = new URL(r.url());
    if (url.protocol === "blob:") return;
    assert.equal(url.origin, origin);
    assert.ok(!url.pathname.startsWith("/_events/"), "Browser tests must never send live counts");
  });
  if (!live)
    await page.route(origin + "/**", (route) => {
      const name = new URL(route.request().url()).pathname;
      const file = path.join(root, name.endsWith("/") ? name + "index.html" : name);
      return route.fulfill({
        body: fs.readFileSync(file),
        headers: { "content-type": types[path.extname(file)], "content-security-policy": policy },
      });
    });
  if (options.before) await page.addInitScript(options.before, options.argument);
  const response = await page.goto(origin + address);
  assert.equal(response.status(), 200);
  assert.equal(response.headers()["content-security-policy"], policy);
  if (live) {
    const headers = response.headers();
    assert.equal(headers["referrer-policy"], "no-referrer");
    assert.equal(headers["x-content-type-options"], "nosniff");
    assert.equal(headers["x-frame-options"], undefined);
    assert.equal(headers["set-cookie"], undefined);
  }
  if (address === "/#demo") await page.locator("#note:enabled").waitFor();
  await page.evaluate(() => document.fonts.ready);
  return page;
}
async function close(page) {
  assert.deepEqual(page.errors, []);
  assert.deepEqual(await page.context().cookies(), []);
  await page.context().close();
}
// Playwright's screenshots in WebKit add a style that the page's policy refuses.
const shot = async (page, name, options) =>
  shots && !name.startsWith("safari") && page.screenshot({ path: path.join(shots, name + ".png"), ...options });
const line = (page) => page.locator("#source mark").textContent();
const verdict = (page) => page.innerText("#verdict");
const press = (page, name) => page.locator("#report").getByRole("button", { name }).click();

// The drawing and the handle must show the note in the same place.
async function aligned(page) {
  const [drawn, handle] = await page.evaluate(() => {
    const box = (e) => {
      const r = e.getBoundingClientRect();
      return [r.left, r.top, r.width];
    };
    const text = [...document.querySelectorAll("#drawing text")].find((t) => t.textContent.startsWith("Fraud check"));
    return [box(text), box(document.getElementById("note"))];
  });
  const middle = (b) => b[0] + b[2] / 2;
  assert.ok(Math.abs(middle(drawn) - middle(handle)) < 3, "The handle is on the note");
  assert.ok(drawn[1] >= handle[1]);
}

async function desktop(browser) {
  const page = await open(browser, { viewport: { width: 1440, height: 900 }, acceptDownloads: true }, "/#demo");
  assert.ok(await page.locator("#note").evaluate(n => n.getBoundingClientRect().top > 0));
  const start = await line(page);
  await aligned(page);
  await shot(page, "desktop-1");

  // Drag the note onto Orders, one edit however far it goes.
  const from = await page.locator("#note").boundingBox();
  const scale = await page.locator("#drawing svg").evaluate(svg => svg.getBoundingClientRect().width / svg.viewBox.baseVal.width);
  await page.mouse.move(from.x + 40, from.y + 30);
  await page.mouse.down();
  await page.mouse.move(from.x + 42, from.y + 30 + (240 - 96) * scale, { steps: 12 });
  await page.mouse.up();
  assert.match(await line(page), /x=264 y=240$/);
  assert.equal(await verdict(page), "Overlap with Orders");
  const json = JSON.parse(await page.textContent("#json"));
  const blocked = json.errors.some(issue => issue.code === "edge_collision");
  assert.equal(await page.innerText("#detail"), "The note overlaps Orders by 116 × 48 px." + (blocked ? " The note blocks a connector." : ""));
  assert.deepEqual(json.errors[0].geometry.overlap, { x: 276, y: 268, w: 116, h: 48 });
  assert.equal(await page.locator("#export").isDisabled(), true);
  assert.equal(await page.locator("#marks .clash").count(), 1);
  await aligned(page);
  await shot(page, "desktop-2");
  {
    const file = page.waitForEvent("download");
    await page.click("#file summary");
    await page.click("#download-source");
    const downloaded = await file;
    assert.equal(downloaded.suggestedFilename(), "checkout.kdl");
    assert.equal(fs.readFileSync(await downloaded.path(), "utf8"), await page.textContent("#source"));
    await page.locator("#demo").scrollIntoViewIfNeeded();
  }

  await press(page, "Review a repair");
  assert.equal(await verdict(page), "Move the note 68 px up");
  assert.match(await page.innerText("#line del"), /y=240$/);
  assert.match(await page.innerText("#line ins"), /y=172$/);
  assert.match(await line(page), /y=240$/, "A review changes nothing");
  await press(page, "Show 148 px right instead");
  assert.match(await page.innerText("#line ins"), /x=412 y=240$/);
  await press(page, "Cancel");
  assert.equal(await verdict(page), "Overlap with Orders");
  await press(page, "Review a repair");
  await shot(page, "desktop-3");
  await press(page, "Apply repair");
  assert.match(await line(page), /x=264 y=172$/);
  assert.equal(await verdict(page), "No overlaps");
  assert.deepEqual(JSON.parse(await page.textContent("#json")), { ok: true });
  await shot(page, "desktop-4", { fullPage: true });

  const waiting = page.waitForEvent("download");
  await page.click("#export");
  const download = await waiting;
  assert.equal(download.suggestedFilename(), "checkout.svg");
  const svg = fs.readFileSync(await download.path(), "utf8");
  assert.ok(svg.length > 2e6 && svg.startsWith("<svg ") && svg.endsWith("</svg>") && !svg.includes("{{"));
  await page.getByText("Saved checkout.svg.").waitFor();

  await page.click("#undo");
  assert.match(await line(page), /y=240$/);
  await page.click("#undo");
  assert.equal(await line(page), start);
  assert.equal(await page.evaluate(() => document.activeElement.id), "note");

  // A repair can end outside the usual area. The stage then shows more.
  await press(page, "Show me an overlap");
  await press(page, "Review a repair");
  await press(page, "Show 148 px right instead");
  await press(page, "Apply repair");
  assert.match(await line(page), /x=412 y=240$/);
  await aligned(page);
  await page.click("#reset");
  assert.equal(await line(page), start);
  await close(page);
}

async function keyboard(browser) {
  const page = await open(browser, { viewport: { width: 1280, height: 720 } }, "/#demo");
  await page.focus("#note");
  const scroll = await page.evaluate(() => scrollY);
  for (let n = 0; n < 4; n++) await page.keyboard.press("ArrowLeft");
  assert.match(await line(page), /x=168 y=96$/);
  assert.equal(await verdict(page), "Overlap with Shopper");
  assert.equal(await page.evaluate(() => scrollY), scroll, "Arrow keys move the note and not the page");
  await page.keyboard.press("ArrowDown");
  await page.keyboard.press("ArrowUp");
  await page.focus("#actions button");
  await page.keyboard.press("Enter");
  assert.equal(await page.evaluate(() => document.activeElement.id), "verdict");
  await page.keyboard.press("Tab");
  await page.keyboard.press("Enter");
  assert.equal(await verdict(page), "No overlaps");
  // Longer text needs more room at the same position.
  await page.click("#reset");
  await page.focus('[data-text="1"]');
  await page.keyboard.press("Enter");
  assert.equal(await page.getAttribute('[data-text="1"]', "aria-pressed"), "true");
  assert.match(await line(page), /Fraud check for large/);
  await aligned(page);
  // Sceno approves no repair in the middle of several arrows.
  await page.focus("#note");
  for (let n = 0; n < 6; n++) await page.keyboard.press("ArrowLeft");
  for (let n = 0; n < 7; n++) await page.keyboard.press("ArrowDown");
  assert.match(await page.innerText("#detail"), /couldn’t verify a clear move/);
  assert.equal(await page.locator("#actions button").count(), 0);
  await close(page);
}

async function touch(browser, name, options) {
  const page = await open(browser, { hasTouch: true, ...options }, "/#demo");
  await page.waitForFunction(() => Math.abs(document.getElementById("demo").getBoundingClientRect().top) < 48);
  for (let n = 0; n < 6; n++) await page.locator('[data-move="0,1"]').tap();
  assert.equal(await verdict(page), "Overlap with Orders");
  const action = await page.getByRole("button", { name: "Review a repair" }).boundingBox();
  assert.ok(action.y + action.height <= page.viewportSize().height, "Diagram, controls and repair fit on the screen");
  await page.getByRole("button", { name: "Review a repair" }).tap();
  await shot(page, name + "-1");
  const apply = await page.getByRole("button", { name: "Apply repair" }).boundingBox();
  assert.ok(apply.y + apply.height <= page.viewportSize().height, "The review fits on the screen");
  await page.getByRole("button", { name: "Apply repair" }).tap();
  assert.equal(await verdict(page), "No overlaps");
  await page.locator("#undo").tap();
  assert.equal(await verdict(page), "Overlap with Orders");
  for (const button of await page.locator("button:visible").all()) {
    const { width, height } = await button.boundingBox();
    assert.ok(width >= 40 && height >= 40, "Touch targets are large enough");
  }
  await shot(page, name + "-2", { fullPage: true });
  await page.locator("#reset").tap();
  // A finger drags the note instead of the page.
  if (browser.browserType().name() === "chromium") {
    await page.locator("#note").scrollIntoViewIfNeeded();
    const note = await page.locator("#note").boundingBox();
    const client = await page.context().newCDPSession(page);
    const at = (type, dx) =>
      client.send("Input.dispatchTouchEvent", { type, touchPoints: type === "touchEnd" ? [] : [{ x: note.x + 30 + dx, y: note.y + 20 }] });
    await at("touchStart", 0);
    for (let dx = 0; dx >= -100; dx -= 10) await at("touchMove", dx);
    await at("touchEnd");
    assert.equal(await verdict(page), "Overlap with Shopper");
  }
  await close(page);
}

async function layout(browser) {
  const page = await open(browser, live ? {} : { permissions: ["clipboard-read", "clipboard-write"] }, "/#demo");
  for (const width of [320, 360, 390, 640, 768, 960, 1024, 1280, 1440, 1920]) {
    await page.setViewportSize({ width, height: 900 });
    await page.evaluate(() => new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done))));
    assert.equal(await page.evaluate(() => document.documentElement.scrollWidth), width);
    assert.deepEqual(
      await page.evaluate(() =>
        [...document.querySelectorAll("h1, h2, h3, p, header, .controls, .report, #line")]
          .filter((e) => !e.matches(".sr") && e.scrollWidth > e.clientWidth + 1)
          .map((e) => e.className || e.textContent),
      ),
      [],
      "Nothing is cut off at " + width,
    );
    await aligned(page);
  }
  if (!live)
    for (const button of await page.locator("[data-copy]").all()) {
      await button.click();
      const command = await button.locator("xpath=preceding-sibling::pre").textContent();
      assert.equal(await page.evaluate(() => navigator.clipboard.readText()), command);
    }
  const links = await page.locator("a").evaluateAll((all) => all.map((a) => a.href));
  for (const link of ["https://nheer.io/?v=1", "https://github.com/niklas-heer/sceno", "https://github.com/niklas-heer/sceno#readme"])
    assert.ok(links.includes(link), link);
  assert.ok(links.some((link) => /\/releases\/tag\/v\d+\.\d+\.\d+$/.test(link)));
  assert.equal(await page.locator("link[rel=canonical]").getAttribute("href"), origin + "/");
  await close(page);
}

async function accessibility(browser) {
  const axe = fs.readFileSync(require.resolve("axe-core/axe.min.js"), "utf8");
  for (const width of [390, 1440]) {
    const page = await open(browser, { viewport: { width, height: 900 } }, "/#demo");
    await page.evaluate(axe);
    for (const name of [null, "Show me an overlap", "Review a repair"]) {
      if (name) await press(page, name);
      const { violations } = await page.evaluate(() => window.axe.run());
      assert.deepEqual(
        violations.flatMap((v) => v.nodes.map((n) => `${v.id}: ${n.target} ${n.failureSummary}`)),
        [],
      );
    }
    await close(page);
  }
}

// Emulate a visible visit offline. Every count fails, so this also checks the
// demo during a counter outage and exactly what would leave the page.
async function counters(browser) {
  for (const mode of ["normal", "dnt", "gpc", "automated"]) {
    const page = await open(browser, {
      argument: mode,
      before: (mode) => {
        Object.defineProperties(navigator, {
          webdriver: { value: mode === "automated" },
          doNotTrack: { value: mode === "dnt" ? "1" : null },
          globalPrivacyControl: { value: mode === "gpc" },
        });
        window.events = [];
        const real = window.fetch;
        window.fetch = async (path, init) => {
          if (!String(path).startsWith("/_events/")) return real(path, init);
          window.events.push([path, init]);
          throw Error("offline");
        };
        navigator.clipboard.writeText = async () => {
          throw Error("blocked");
        };
        document.addEventListener("click", (e) => {
          if (e.target.closest('a[href^="https:"]')) e.preventDefault();
        });
      },
    }, "/#demo");
    const names = () => page.evaluate(() => window.events.map(([path]) => path));
    const sent = (list) => (mode === "normal" ? list.map((name) => "/_events/" + name) : []);
    // Looking around and starting over are not counted.
    await page.click("#note");
    await page.click("summary", { timeout: 300 }).catch(() => {});
    assert.deepEqual(await names(), sent(["view"]));
    for (let n = 0; n < 2; n++) {
      await press(page, "Show me an overlap");
      await press(page, "Review a repair");
      if (!n) assert.deepEqual(await names(), sent(["view", "edit"]));
      await press(page, "Apply repair");
      await page.click("#undo");
      await page.click("#reset");
      const waiting = page.waitForEvent("download");
      await page.click("#export");
      await waiting;
      await page.getByText("Saved checkout.svg.").waitFor();
    }
    for (const button of await page.locator("[data-copy]").all()) await button.click();
    assert.equal(
      await page.evaluate(() => getSelection().toString()),
      "curl -fsSL https://raw.githubusercontent.com/niklas-heer/sceno/main/scripts/install.sh | bash",
    );
    for (const link of await page.locator('[data-count="github"]').all()) await link.click();
    assert.deepEqual(await names(), sent(["view", "edit", "repair", "undo", "export", "install", "github"]));
    for (const [, init] of await page.evaluate(() => window.events))
      assert.deepEqual(init, {
        method: "POST",
        headers: { "X-Site-Event": "1" },
        credentials: "omit",
        referrerPolicy: "no-referrer",
        redirect: "error",
        keepalive: true,
      });
    await close(page);
  }
}

// Keep the social image in sync with the real homepage.
async function social(browser) {
  const page = await open(browser, { viewport: { width: 1200, height: 630 } });
  await shot(page, "social");
  await close(page);
}

async function guide(browser) {
  const page = await open(browser, { viewport: { width: 1280, height: 870 } });
  const requests = () => page.evaluate(() => performance.getEntriesByType("resource").map(r => new URL(r.name).pathname));
  assert.equal((await requests()).includes("/scenes.json"), false);
  assert.equal((await requests()).includes("/studio/"), false);
  await page.getByRole("button", { name: "Build pipeline" }).click();
  assert.ok(await page.locator("#approval").isVisible());
  const source = await page.locator("#approval pre").textContent();
  await page.locator("#approval .link").click();
  await page.locator("#paper svg").waitFor();
  assert.equal(await page.locator("#source").inputValue(), source);
  assert.equal(await page.innerText("#filename"), "approval.kdl");
  await page.goto(origin + "/simulation/");
  await page.locator("#diagram svg").waitFor();
  await page.click("#reset");
  await page.click("#step");
  await page.locator("#queued", { hasText: "400" }).waitFor();
  await page.click("#auto");
  await page.click("#step");
  await page.locator("#workers", { hasText: "3" }).waitFor();
  assert.equal(await page.innerText("#queued"), "0");
  await page.goto(origin + "/walkthrough/");
  await page.keyboard.press("ArrowRight");
  assert.equal(await page.innerText("h1"), "Worker offline");
  await page.goto(origin + "/docs/");
  await page.keyboard.press("/");
  await page.locator("#search input").fill("edge_hidden");
  await page.locator("#results a").first().waitFor();
  await page.keyboard.press("Enter");
  await page.waitForURL(origin + "/docs/errors/#edge_hidden");
  await page.setViewportSize({ width: 375, height: 812 });
  await page.locator(".chapters summary").click();
  await page.locator(".chapters").getByText("Shapes and icons").click();
  assert.ok(await page.locator(".catalog svg").count() > 50);
  assert.equal(await page.locator(".icons svg text").count(), 0, "An icon sample never paints the node ID over the icon");
  const server = page.locator("#icon-server svg");
  assert.ok(await server.nth(1).isVisible());
  await page.locator("#show-art").uncheck();
  assert.ok(await server.first().isVisible());
  assert.equal(await server.nth(1).isVisible(), false);
  await page.locator("#toggle").click();
  await page.locator("#menu").getByText("Documentation").click();
  await page.waitForURL(origin + "/docs/");
  const axe = fs.readFileSync(require.resolve("axe-core/axe.min.js"), "utf8");
  for (const address of ["/docs/", "/docs/shapes/", "/docs/cli/"]) {
    await page.goto(origin + address);
    await page.evaluate(axe);
    for (const width of [360, 1280]) {
      await page.setViewportSize({ width, height: 850 });
      assert.equal(await page.evaluate(() => document.documentElement.scrollWidth), width);
      const { violations } = await page.evaluate(() => window.axe.run());
      assert.deepEqual(violations.flatMap(v => v.nodes.map(n => v.id + " " + n.target)), []);
    }
  }
  await close(page);
}

(async () => {
  if (shots) fs.mkdirSync(shots, { recursive: true });
  const browser = await chromium.launch();
  const phone = { viewport: { width: 390, height: 780 }, isMobile: true };
  try {
    if (shots) await social(browser);
    await guide(browser);
    await desktop(browser);
    await keyboard(browser);
    await touch(browser, "phone", phone);
    await layout(browser);
    await accessibility(browser);
    // Only the local tests emulate visitors with counting enabled.
    if (live) {
      const page = await open(browser);
      assert.equal((await page.request.get(origin + "/missing-check/")).status(), 404);
      await close(page);
    } else await counters(browser);
  } finally {
    await browser.close();
  }
  // Safari's engine, when Playwright has it.
  if (fs.existsSync(webkit.executablePath())) {
    const safari = await webkit.launch();
    try {
      await touch(safari, "safari", phone);
    } finally {
      await safari.close();
    }
  } else console.log("Skipped WebKit: it is not installed.");
  console.log("Desktop, keyboard, touch, layout and accessibility passed", live ? origin : "locally");
  console.log(live ? "Live 404 passed. No counts sent." : "Counter checks passed.");
})().catch((e) => {
  console.error(e);
  process.exitCode = 1;
});
