// The demo's rules. Every result comes from scenes.json, which Sceno wrote
// while the site was built. Nothing here measures or repairs a diagram.

export const parse = (key) => key.split(",").map(Number); // text, x, y
const clamp = (n, [low, high]) => Math.min(high, Math.max(low, n));

// The nearest position to which a visitor can drag the note.
export function nearest(data, key, x, y) {
  const snap = (n, range) => clamp(Math.round(n / data.step) * data.step, range);
  return [parse(key)[0], snap(x, data.x), snap(y, data.y)].join();
}

// The next position in one direction. A repair can leave the note between two
// positions, so this goes to the next one instead of adding a fixed distance.
export function step(data, key, dx, dy) {
  const [text, x, y] = parse(key);
  const next = (n, way, range) => {
    if (!way) return clamp(Math.round(n / data.step) * data.step, range);
    const to = way > 0 ? Math.floor(n / data.step) + 1 : Math.ceil(n / data.step) - 1;
    return clamp(to * data.step, range);
  };
  // Keep the other coordinate where a repair put it, if Sceno knows that spot.
  const exact = [text, dx ? next(x, dx, data.x) : x, dy ? next(y, dy, data.y) : y].join();
  return exact in data.scenes ? exact : [text, next(x, dx, data.x), next(y, dy, data.y)].join();
}

export function retext(data, key, text) {
  const [, x, y] = parse(key);
  const exact = [text, x, y].join();
  return exact in data.scenes ? exact : nearest(data, exact, x, y);
}

// The KDL file for a result, as lines.
export function source(data, key) {
  const [text, x, y] = parse(key);
  return data.source.trimEnd().split("\n").map((line) =>
    line.replace(/^( *shape note plan )"[^"]*" x=\S+ y=\S+/, (_, start) => `${start}"${data.texts[text]}" x=${x} y=${y}`),
  );
}
export const noteLine = (data) => data.source.split("\n").findIndex((line) => /^ *shape note plan /.test(line));

// The part of the stage to show. Some repairs end outside the usual area.
export function stageBox(data, key) {
  const [x, y, w, h] = data.box;
  const [x2, y2, w2, h2] = data.scenes[key].box;
  const left = Math.min(x, x2);
  const top = Math.min(y, y2);
  return [left, top, Math.max(x + w, x2 + w2) - left, Math.max(y + h, y2 + h2) - top];
}

const raw = (data, key) => data.scenes[key].svg.map((i) => data.pieces[i]).join("");

// The drawing for the page, which already has the font.
export const drawing = (data, key) =>
  raw(data, key)
    .replace("{{fonts}}", "")
    .replace(/viewBox="[^"]*" width="[^"]*" height="[^"]*"/, `viewBox="${stageBox(data, key).join(" ")}"`);

// The file that 'sceno render --format svg' writes, byte for byte. Fonts are
// the four Inter files in base64, from regular to bold.
export const exported = (data, key, fonts) =>
  raw(data, key).replace("{{fonts}}", () => data.fontCSS.map((text, i) => text + (fonts[i] ?? "")).join(""));

const labels = { shopper: "Shopper", api: "Checkout API", orders: "Orders", queue: "Job queue", mailer: "Mailer" };
export const other = (issue) => labels[issue.nodes.find((id) => id !== "plan")];

export function problem(issue, clearance) {
  if (issue.code === "edge_collision") return "The note blocks a connector.";
  if (!issue.geometry?.overlap) return issue.message;
  const { w, h } = issue.geometry.overlap;
  const name = other(issue);
  return w > 0 && h > 0 ? `The note overlaps ${name} by ${w} × ${h} px.` : `The note is too close to ${name}. This diagram needs ${clearance} px between shapes.`;
}

export function way([dx, dy]) {
  return dx ? `${Math.abs(dx)} px ${dx > 0 ? "right" : "left"}` : `${Math.abs(dy)} px ${dy > 0 ? "down" : "up"}`;
}

// Repairs that passed Sceno's own check, shortest move first.
export function repairs(scene) {
  const seen = new Set();
  return scene.repairs
    .filter((r) => r.ok && !seen.has(r.to) && seen.add(r.to))
    .sort((a, b) => Math.hypot(...a.move) - Math.hypot(...b.move));
}
