// Connects the results in demo.js to the page. The diagram stays in this tab.
import { drawing, exported, nearest, noteLine, other, parse, problem, repairs, retext, source, stageBox, step, way } from "./demo.js";

// Only these fixed names are counted, each at most once per page load.
const counted = new Set();
async function count(action) {
  if (
    location.origin !== "https://sceno.nheer.io" ||
    navigator.webdriver ||
    navigator.globalPrivacyControl ||
    navigator.doNotTrack === "1" ||
    counted.has(action)
  )
    return;
  counted.add(action);
  try {
    await fetch("/_events/" + action, {
      method: "POST",
      headers: { "X-Site-Event": "1" },
      credentials: "omit",
      referrerPolicy: "no-referrer",
      redirect: "error",
      keepalive: true,
    });
  } catch {
    // The page works the same without counting.
  }
}
function countView() {
  if (document.visibilityState !== "visible") return;
  count("view");
  document.removeEventListener("visibilitychange", countView);
}
document.addEventListener("visibilitychange", countView);
countView();
for (const link of document.querySelectorAll("a[data-count]"))
  link.addEventListener("click", () => count(link.dataset.count));

for (const button of document.querySelectorAll("[data-copy]"))
  button.addEventListener("click", async () => {
    const command = button.previousElementSibling;
    count("install");
    try {
      await navigator.clipboard.writeText(command.textContent);
      button.textContent = "Copied";
      document.getElementById("copied").textContent = "Copied the command.";
      setTimeout(() => (button.textContent = "Copy"), 2000);
    } catch {
      getSelection().selectAllChildren(command);
      document.getElementById("copied").textContent = "Selected the command. Copy it with your keyboard.";
    }
  });

const el = (id) => document.getElementById(id);
const make = (tag, text = "", name = "") => Object.assign(document.createElement(tag), { textContent: text, className: name });

let data;
let key;
let review = null; // the repair under review
let history = [];
let dragging = false;

function place(node, { x, y, w, h }) {
  const [left, top, width, height] = stageBox(data, key);
  Object.assign(node.style, {
    left: ((x - left) / width) * 100 + "%",
    top: ((y - top) / height) * 100 + "%",
    width: (w / width) * 100 + "%",
    height: (h / height) * 100 + "%",
  });
  return node;
}

function button(text, name, action) {
  const node = make("button", text, name);
  node.type = "button";
  node.addEventListener("click", action);
  return node;
}

function draw() {
  const scene = data.scenes[key];
  const svg = new DOMParser().parseFromString(drawing(data, key), "image/svg+xml").documentElement;
  el("drawing").replaceChildren(document.importNode(svg, true));
  place(el("note"), scene.rect);
  el("marks").replaceChildren(
    ...scene.errors.filter(issue => issue.geometry?.overlap).map(issue => place(make("i", "", "clash"), issue.geometry.overlap)),
    ...(review ? [place(make("i", "", "target"), data.scenes[review.to].rect)] : []),
  );
  const [text] = parse(key);
  el("note").setAttribute("aria-label", "Yellow note: " + data.texts[text].replaceAll("\\n", " "));
  for (const choice of document.querySelectorAll("[data-text]"))
    choice.setAttribute("aria-pressed", String(Number(choice.dataset.text) === text));
  el("undo").disabled = !history.length;
  el("reset").disabled = !history.length;
  report(scene);
  if (!dragging) files(scene);
}

function report(scene) {
  const index = noteLine(data);
  const line = source(data, key)[index].trim();
  const options = repairs(scene);
  el("report").dataset.state = review ? "review" : scene.ok ? "ok" : "clash";
  if (review) {
    el("verdict").textContent = `Move the note ${way(review.move)}`;
    el("detail").textContent = `Sceno checked this position: no errors. Visual score: ${data.scenes[review.to].score}, before: ${scene.score}.`;
    el("line").replaceChildren(make("del", "- " + line), make("ins", "+ " + source(data, review.to)[index].trim()));
    el("actions").replaceChildren(
      button("Apply repair", "main", () => {
        const to = review.to;
        change(to, "repair");
        el("verdict").focus({ preventScroll: true });
      }),
      ...options
        .filter((r) => r.to !== review.to)
        .map((r) => button(`Show ${way(r.move)} instead`, "plain", () => open(r))),
      button("Cancel", "plain", () => open(null)),
    );
  } else {
    el("line").textContent = line;
    if (scene.ok) {
      el("verdict").textContent = "No overlaps";
      el("detail").textContent = `Every shape has the space it needs. Visual score: ${scene.score} out of 100.`;
      el("actions").replaceChildren(
        button("Show me an overlap", "", () => {
          change([parse(key)[0], 264, 240].join(), "edit");
          el("verdict").focus({ preventScroll: true });
        }),
      );
    } else {
      const names = scene.errors.filter(issue => issue.code === "collision").map(other);
      el("verdict").textContent = names.length ? "Overlap with " + new Intl.ListFormat("en").format(names) : "Connector blocked";
      const problems = [...new Set(scene.errors.map(issue => problem(issue, data.clearance)))].join(" ");
      el("detail").textContent = options.length
        ? problems
        : `${problems} Sceno couldn’t verify a clear move. The note might still cover an arrow or another shape. Drag it to an open spot.`;
      el("actions").replaceChildren(
        ...options.slice(0, 1).map((r) => button("Review a repair", "", () => open(r))),
      );
    }
  }
  const warnings = scene.warnings;
  el("warnings").hidden = !warnings.length || !!review;
  el("warnings").querySelector("summary").textContent =
    warnings.length === 1 ? "1 warning" : `${warnings.length} warnings`;
  el("warnings").querySelector("ul").replaceChildren(...warnings.map((w) => make("li", w.message)));
  el("export").disabled = !scene.ok;
  el("saved").textContent = scene.ok
    ? "The same file Sceno writes on your computer."
    : "Resolve the errors to download the SVG.";
}

function files(scene) {
  const index = noteLine(data);
  el("source").replaceChildren(
    ...source(data, key).flatMap((line, i) => [
      i === index ? make("mark", line, scene.ok ? "" : "clash") : line,
      "\n",
    ]),
  );
  el("json").textContent = JSON.stringify(
    scene.ok
      ? { ok: true }
      : { ok: false, errors: scene.errors.map(({ code, message, geometry, repairs }) => ({ code, message, geometry, repairs })) },
    null,
    2,
  );
}

function open(repair) {
  review = repair;
  draw();
  el("verdict").focus({ preventScroll: true });
}

function change(to, kind) {
  if (to === key) return;
  history.push(key);
  key = to;
  review = null;
  draw();
  count(kind);
}

const move = (dx, dy) => change(step(data, key, dx, dy), "edit");

function connect() {
  const note = el("note");
  const stage = el("stage");
  const point = (event) => {
    const area = stage.getBoundingClientRect();
    const [left, top, width] = stageBox(data, key);
    const scale = width / area.width;
    return [left + (event.clientX - area.left) * scale, top + (event.clientY - area.top) * scale];
  };
  let grab;
  note.addEventListener("pointerdown", (event) => {
    if (event.button) return;
    const [x, y] = point(event);
    const { rect } = data.scenes[key];
    grab = { from: key, x: x - rect.x, y: y - rect.y, startX: event.clientX, startY: event.clientY };
    note.setPointerCapture(event.pointerId);
  });
  note.addEventListener("pointermove", (event) => {
    if (!grab) return;
    if (!dragging && Math.hypot(event.clientX - grab.startX, event.clientY - grab.startY) < 4) return;
    dragging = true;
    const [x, y] = point(event);
    const to = nearest(data, key, x - grab.x, y - grab.y);
    if (to === key) return;
    key = to;
    review = null;
    draw();
  });
  const drop = () => {
    if (grab && key !== grab.from) {
      history.push(grab.from);
      el("undo").disabled = el("reset").disabled = false;
      files(data.scenes[key]);
      count("edit");
    }
    grab = null;
    dragging = false;
  };
  note.addEventListener("pointerup", drop);
  note.addEventListener("pointercancel", drop);
  note.addEventListener("lostpointercapture", drop);
  note.addEventListener("keydown", (event) => {
    const way = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] }[event.key];
    if (!way || event.ctrlKey || event.metaKey || event.altKey) return;
    event.preventDefault();
    move(...way);
  });
  for (const node of document.querySelectorAll("[data-move]"))
    node.addEventListener("click", () => move(...node.dataset.move.split(",").map(Number)));
  for (const node of document.querySelectorAll("[data-text]"))
    node.addEventListener("click", () => change(retext(data, key, Number(node.dataset.text)), "edit"));
  const back = (to) => {
    key = to;
    review = null;
    draw();
    // The button that was pressed may now be disabled.
    if (!history.length) note.focus({ preventScroll: true });
  };
  el("undo").addEventListener("click", () => {
    if (!history.length) return;
    back(history.pop());
    count("undo");
  });
  el("reset").addEventListener("click", () => {
    history = [];
    back(data.start);
  });
  el("download-source").disabled = false;
  el("download-source").addEventListener("click", () => {
    saveFile("checkout.kdl", source(data, key).join("\n") + "\n", "text/plain");
  });
  el("export").addEventListener("click", download);
  for (const node of document.querySelectorAll("#note, [data-move], [data-text]")) node.disabled = false;
}

function saveFile(filename, contents, type) {
  const link = document.createElement("a");
  link.href = URL.createObjectURL(new Blob([contents], { type }));
  link.download = filename;
  link.click();
  setTimeout(() => URL.revokeObjectURL(link.href), 10000);
}

async function download() {
  const wanted = key;
  el("export").disabled = true;
  el("saved").textContent = "Adding the fonts…";
  try {
    const fonts = await Promise.all(
      ["Regular", "Medium", "SemiBold", "Bold"].map(async (weight) => {
        const response = await fetch(`/fonts/Inter-${weight}.ttf`);
        if (!response.ok) throw Error(weight);
        const bytes = new Uint8Array(await response.arrayBuffer());
        let text = "";
        for (let i = 0; i < bytes.length; i += 32768) text += String.fromCharCode(...bytes.subarray(i, i + 32768));
        return btoa(text);
      }),
    );
    saveFile("checkout.svg", exported(data, wanted, fonts), "image/svg+xml");
    count("export");
    el("saved").textContent = "Saved checkout.svg.";
  } catch {
    el("saved").textContent = "The download failed. Check your connection and try again.";
  }
  el("export").disabled = !data.scenes[key].ok;
}

for (const tab of document.querySelectorAll("[data-example]")) {
  tab.onclick = () => {
    for (const other of document.querySelectorAll("[data-example]")) {
      other.setAttribute("aria-pressed", String(tab === other));
      el(other.getAttribute("aria-controls")).hidden = other !== tab;
    }
  };
}

// The repair data is larger than the rest of the homepage. Visitors who go
// straight to Studio or the docs never need to fetch it.
if ("IntersectionObserver" in window) {
  await new Promise(resolve => {
    const observer = new IntersectionObserver(([entry]) => {
      if (entry.isIntersecting) {
        observer.disconnect();
        resolve();
      }
    }, { rootMargin: "600px" });
    observer.observe(el("demo"));
  });
}
try {
  const response = await fetch("/scenes.json");
  if (!response.ok) throw Error(response.status);
  data = await response.json();
  key = data.start;
  connect();
  draw();
} catch (error) {
  console.warn(error);
  el("verdict").textContent = "The demo didn’t load";
  el("detail").textContent = "Reload the page to try again.";
}
