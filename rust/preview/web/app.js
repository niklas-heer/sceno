"use strict";

(() => {
  const $ = (id) => document.getElementById(id);
  const svgNS = "http://www.w3.org/2000/svg";
  const requestOrder = new ScenoState.RequestOrder();
  const ui = { state: null, slide: 0, renderedRevision: null, renderedSlide: null, selected: null, issue: null, sourceRevision: null, baseline: "", draftDirty: false, conflict: false, busy: false, proposal: null, proposalSequence: 0, fetching: false, refreshAgain: false, eventSource: null, retry: null, toast: null, transform: { x: 0, y: 0, scale: 1 }, viewport: null, drag: null };
  const tokenURL = new URL(location.href);
  let token = tokenURL.searchParams.get("token") || sessionStorage.getItem("sceno-token") || "";
  if (tokenURL.searchParams.has("token")) {
    sessionStorage.setItem("sceno-token", token);
    tokenURL.searchParams.delete("token");
    history.replaceState(null, "", tokenURL.pathname + tokenURL.search + tokenURL.hash);
  }

  function node(tag, className, text) {
    const el = document.createElement(tag);
    if (className) el.className = className;
    if (text !== undefined && text !== null) el.textContent = String(text);
    return el;
  }
  function icon(name) {
    const svg = document.createElementNS(svgNS, "svg");
    const use = document.createElementNS(svgNS, "use");
    use.setAttribute("href", `#icon-${name}`);
    svg.append(use);
    svg.setAttribute("aria-hidden", "true");
    return svg;
  }
  function finite(value, fallback = 0) { return Number.isFinite(Number(value)) ? Number(value) : fallback; }
  function format(value) { return Number.isFinite(Number(value)) ? Number(value).toLocaleString(undefined, { maximumFractionDigits: 1 }) : "—"; }
  function rect(value) {
    if (!value) return null;
    const out = { x: Number(value.x), y: Number(value.y), w: Number(value.w), h: Number(value.h) };
    return Object.values(out).every(Number.isFinite) && out.w >= 0 && out.h >= 0 ? out : null;
  }
  function currentSlide() { return ui.state?.slides?.[ui.slide] || null; }
  function ready() { return Boolean(ui.state?.valid && ui.state?.render_ready && !ui.state?.file_error); }
  function canInspect() { return Boolean(ui.state?.valid && currentSlide()?.svg && !ui.state?.file_error); }
  function toast(message) {
    clearTimeout(ui.toast);
    $("toast").textContent = message;
    $("toast").hidden = false;
    ui.toast = setTimeout(() => { $("toast").hidden = true; }, 4500);
  }
  function connection(status, message) {
    $("connection-status").className = `live-status ${status}`;
    $("connection-status").lastElementChild.textContent = message;
  }
  async function request(path, body, download = false) {
    const response = await fetch(path, {
      method: body === undefined ? "GET" : "POST",
      headers: { "X-Sceno-Token": token, ...(body === undefined ? {} : { "Content-Type": "application/json" }) },
      ...(body === undefined ? {} : { body: JSON.stringify(body) }),
      cache: "no-store",
    });
    if (!response.ok) {
      const detail = await response.json().catch(() => ({}));
      const error = new Error(detail.message || detail.error || `Request failed (${response.status}).`);
      error.status = response.status;
      error.detail = detail;
      throw error;
    }
    return download ? response : response.json();
  }
  async function refresh() {
    if (ui.fetching || ui.busy) { ui.refreshAgain = true; return; }
    ui.fetching = true;
    const epoch = requestOrder.snapshot();
    try {
      const state = await request("/api/state");
      if (!requestOrder.accepts(epoch)) { ui.refreshAgain = true; return; }
      receive(state);
      connection("connected", "Live · local");

    } catch (error) {
      connection("offline", "Disconnected");
      if (!ui.state) {
        $("canvas-empty").querySelector("h2").textContent = "Preview disconnected";
        $("canvas-empty").querySelector("p").textContent = error.status === 401 || error.status === 403 ? "Open the preview link printed by Sceno to authorize this browser." : "The local preview server is unavailable. It will reconnect automatically.";
      }
      clearTimeout(ui.retry);
      ui.retry = setTimeout(refresh, 2500);
    } finally {
      ui.fetching = false;
      if (ui.refreshAgain) { ui.refreshAgain = false; refresh(); }
    }
  }
  function subscribe() {
    const events = new EventSource(`/api/events?token=${encodeURIComponent(token)}`);
    ui.eventSource = events;
    events.addEventListener("change", () => refresh());
    events.onopen = () => connection("connected", "Live · local");
    events.onerror = () => {
      connection("offline", "Reconnecting");
      clearTimeout(ui.retry);
      ui.retry = setTimeout(refresh, 2500);
    };
  }
  function receive(state) {
    if (!state || typeof state !== "object") return;
    const oldRevision = ui.state?.revision;
    if (ui.state && ui.state.updated_at === state.updated_at && ui.state?.file_error === state.file_error) return;
    ui.state = state;
    const slides = Array.isArray(state.slides) ? state.slides : [];
    ui.slide = Math.min(ui.slide, Math.max(0, slides.length - 1));
    $("document-name").textContent = String(state.filename || "Untitled diagram").split(/[\\/]/).pop();

    document.title = `${$("document-name").textContent} · Sceno`;
    const editor = ScenoState.mergeSource({ value: $("source-editor").value, baseline: ui.baseline, revision: ui.sourceRevision, dirty: ui.draftDirty, conflict: ui.conflict }, state);
    if ($("source-editor").value !== editor.value) $("source-editor").value = editor.value;
    updateCursor();
    ui.baseline = editor.baseline; ui.sourceRevision = editor.revision; ui.draftDirty = editor.dirty; ui.conflict = editor.conflict;
    if (!ui.draftDirty && oldRevision !== undefined && oldRevision !== state.revision) {
      $("source-feedback").classList.remove("error");
      $("source-feedback").textContent = state.valid ? "Source is up to date." : "Review the current source findings to restore the preview.";
    }
    if (ui.proposal && (state.file_error || state.revision !== ui.proposal.revision)) {
      $("apply-repair").disabled = true;
      $("repair-options").disabled = true;
      $("repair-error").textContent = "The source changed after this preview. Close this review and request a fresh suggestion.";
    }
    renderControls();
    renderSlideTabs();
    renderHealth();
    renderFindings();
    renderCanvas();
    renderSelection();
  }
  function setSource(source, revision) {
    $("source-editor").value = source;
    ui.baseline = source;
    ui.sourceRevision = revision;
    ui.draftDirty = false;
    ui.conflict = false;
  }
  function renderControls() {
    $("unsaved-dot").hidden = !ui.draftDirty;
    $("source-conflict").hidden = !ui.conflict;
    $("save-source").disabled = ui.busy || !ui.draftDirty || ui.conflict || Boolean(ui.state?.file_error);
    $("source-editor").readOnly = !ui.state || Boolean(ui.state.file_error);
    $("undo-repair").hidden = !ui.state?.undo_available;
    $("undo-repair").disabled = ui.busy || ui.draftDirty;
    $("export-toggle").disabled = !ready() || ui.busy || ui.draftDirty;
    if ($("export-toggle").disabled) setExportMenu(false);
    document.querySelectorAll(".review-repair").forEach(button => { button.disabled = ui.busy || ui.draftDirty || Boolean(ui.state?.file_error); });
    $("export-toggle").title = ui.draftDirty ? "Save changes before exporting" : ready() ? "Download the current diagram" : "Resolve structural issues before exporting";
  }
  function selectSlide(index) {
    ui.slide = index;
    ui.selected = ui.issue = null;
    renderSlideTabs(); renderHealth(); renderFindings(); renderCanvas(); renderSelection();
    const tab = $("slide-tabs").children[index];
    tab?.focus({ preventScroll: true });
    tab?.scrollIntoView({ block: "nearest", inline: "nearest" });
    $("insights-panel").scrollTop = 0;
  }
  function renderSlideTabs() {
    const tabs = $("slide-tabs");
    tabs.replaceChildren();
    const slides = ui.state?.slides || [];
    tabs.hidden = slides.length < 2;
    if (tabs.hidden) return;
    slides.forEach((slide, index) => {
      const button = node("button");
      button.type = "button";
      button.setAttribute("aria-current", String(index === ui.slide));
      const title = slide.title || `Slide ${index + 1}`;
      button.append(node("span", "slide-number", String(index + 1).padStart(2, "0")), node("span", "", title));
      const blocked = slide.issues.some(issue => issue.category === "structural");
      if (blocked) button.append(node("i", "block-indicator"));
      button.title = blocked ? `${title} · Blocks export` : title;
      button.setAttribute("aria-label", `Slide ${index+1}: ${button.title}`);
      button.addEventListener("click", () => selectSlide(index));
      tabs.append(button);
    });
  }
  function renderHealth() {
    const state = ui.state;
    const deck = state.slides.length > 1;
    const score = state.valid ? finite(state.score) : null;
    $("score-label").textContent = deck ? "Lowest slide score" : "Visual score";
    $("visual-score").textContent = score === null ? "–" : format(score);
    $("quality-progress").style.width = `${Math.min(100, Math.max(0, score || 0))}%`;
    $("readiness").textContent = ui.draftDirty ? "Unsaved changes" : ready() ? "Export ready" : "Export blocked";
    $("readiness").classList.toggle("blocked", !ready() || ui.draftDirty);
    const issues = state.issues || [];
    const blockers = issues.filter(issue => issue.category === "structural");
    const other = blockers.find(issue => issue.slide_index && issue.slide_index !== ui.slide + 1);
    const jump = $("show-blocker");
    jump.hidden = !other || !deck;
    if (!jump.hidden) {
      jump.textContent = `See issue on slide ${other.slide_index} →`;
      jump.onclick = () => selectSlide(other.slide_index - 1);
    }
    $("quality-summary").textContent = ui.conflict ? "The file changed on disk. Review your draft in Source before reloading." : ui.draftDirty ? "The canvas shows the saved file. Save your changes to check and export them." :
      state.file_error ? state.summary : blockers.length ? `Fix ${blockers.length} structural ${blockers.length === 1 ? "issue" : "issues"} before exporting.` :
      ready() ? (issues.length ? "The suggestions below are optional." : "") : state.summary;
    $("findings-title").textContent = deck ? `Slide ${ui.slide + 1} findings` : "Findings";
    $("issue-count").textContent = issues.length;
    $("issue-count").setAttribute("aria-label", `${issues.length} findings across the document`);
  }
  function renderCanvas() {
    const slide = currentSlide();
    document.querySelector('[data-export="walkthrough"]').hidden = !ui.state?.walkthrough_available;
    const png = document.querySelector('[data-export="png"]');
    png.disabled = Boolean(slide?.png_unavailable);
    png.querySelector("small").textContent = png.disabled ? "Too large · use SVG" : "High resolution";
    $("slide-title").textContent = slide?.title || "Preview";
    const bounds = rect(slide?.canvas);
    $("canvas-size").textContent = bounds ? `${format(bounds.w)} × ${format(bounds.h)}` : "—";
    $("canvas-content").classList.toggle("stale", !canInspect());
    if (!canInspect()) {
      const hadPreview = Boolean($("canvas-content").firstElementChild);
      $("preview-error").hidden = false;
      $("preview-error").textContent = ui.state?.file_error || (hadPreview ? `Last valid preview of “${ui.renderedTitle}”. Fix the source to inspect shapes and export.` : "This source needs a fix before it can be rendered. Open Source or review the findings to continue.");
      $("canvas-hint").textContent = hadPreview ? "Last valid preview · source has changed" : "The preview will appear after validation passes";
      $("canvas-empty").hidden = hadPreview;
      if (!hadPreview) {
        $("canvas-empty").querySelector("h2").textContent = "No valid preview yet";
        $("canvas-empty").querySelector("p").textContent = "Check the findings in Insights or edit the KDL in Source.";
        $("canvas-empty").querySelector(".loading-orbit").hidden = true;
      }
      $("canvas-content").querySelectorAll(".inspection-overlay").forEach((el) => el.remove());
      ui.selected = ui.issue = null;
      return;
    }
    $("preview-error").hidden = true;
    $("canvas-empty").hidden = true;
    $("canvas-hint").textContent = "Select a shape to inspect its size and spacing";
    if (ui.renderedRevision === ui.state.revision && ui.renderedSlide === ui.slide) { drawOverlay(); return; }
    const parsed = new DOMParser().parseFromString(slide.svg, "image/svg+xml");
    if (parsed.querySelector("parsererror") || parsed.documentElement.localName !== "svg") {
      $("preview-error").hidden = false;
      $("preview-error").textContent = "The server returned an unreadable SVG. Save the source again to refresh the preview.";
      return;
    }
    const svg = document.importNode(parsed.documentElement, true);
    // Only server-produced SVG enters the canvas. Keep executable content out
    // even if a future renderer accidentally starts emitting it.
    svg.querySelectorAll("script,foreignObject").forEach((el) => el.remove());
    [svg, ...svg.querySelectorAll("*")].forEach((el) => {
      Array.from(el.attributes).forEach((attr) => {
        if (/^on/i.test(attr.name) || (/href$/i.test(attr.name) && !attr.value.startsWith("#"))) el.removeAttribute(attr.name);
      });
    });
    const box = svg.viewBox.baseVal;
    const resized = ui.viewport?.w !== bounds?.w || ui.viewport?.h !== bounds?.h || ui.viewport?.x !== bounds?.x || ui.viewport?.y !== bounds?.y;
    ui.viewport = bounds || { x: box.x, y: box.y, w: box.width, h: box.height };
    svg.setAttribute("width", String(ui.viewport.w));
    svg.setAttribute("height", String(ui.viewport.h));
    svg.setAttribute("role", "group");
    svg.setAttribute("aria-label", `${slide.title || "Diagram preview"}. Shapes can be selected for inspection.`);
    const changedSlide = ui.renderedSlide !== ui.slide;
    const first = ui.renderedRevision === null;
    $("canvas-content").replaceChildren(svg);
    $("zoom-content").hidden = !svg.querySelector(".slide-content");
    ui.renderedTitle = slide.title || `Slide ${ui.slide + 1}`;
    ui.renderedRevision = ui.state.revision;
    ui.renderedSlide = ui.slide;
    drawOverlay();
    if (first || changedSlide || resized) requestAnimationFrame(() => fitCanvas());
    else positionCanvas();
  }
  function drawOverlay() {
    const svg = $("canvas-content").firstElementChild;
    if (!svg) return;
    if (!canInspect()) return;
    const group = svg.querySelector(".inspection-overlay") || makeTargets(svg);
    group.querySelectorAll(".selected-bounds,.finding-bounds").forEach(el => el.remove());
    if (ui.selected) {
      const selected = currentSlide().nodes.find(item => item.id === ui.selected);
      if (rect(selected?.bounds)) group.append(svgRect(selected.bounds, "selected-bounds"));
    }
    if (ui.issue) {
      const issue = currentSlide().issues.find(item => item.id === ui.issue);
      const geometry = issue?.geometry || {};
      Object.values(geometry.bounds || {}).forEach(bounds => { if (rect(bounds)) group.append(svgRect(bounds, "finding-bounds")); });
      if (rect(geometry.overlap)) group.append(svgRect(geometry.overlap, "finding-bounds"));
    }
  }
  function makeTargets(svg) {
    const group = document.createElementNS(svgNS, "g");
    group.classList.add("inspection-overlay");
    // Large containers go first, leaving their smaller children clickable.
    const nodes = [...(currentSlide().nodes || [])].sort((a, b) => finite(b.bounds?.w) * finite(b.bounds?.h) - finite(a.bounds?.w) * finite(a.bounds?.h));
    nodes.forEach((item) => {
      const bounds = rect(item.bounds);
      if (!bounds) return;
      const target = svgRect(bounds, "hit-target");
      target.setAttribute("tabindex", "0");
      target.setAttribute("role", "button");
      target.setAttribute("aria-label", `Inspect ${item.label || item.id}`);
      const title = document.createElementNS(svgNS, "title");
      title.textContent = `${item.label || item.id} · ${format(bounds.w)} × ${format(bounds.h)}`;
      target.append(title);
      target.addEventListener("click", (event) => { event.stopPropagation(); if (!ui.drag?.moved) selectNode(item.id); });
      target.addEventListener("keydown", (event) => { if (event.key === "Enter" || event.key === " ") { event.preventDefault(); selectNode(item.id); } });
      group.append(target);
    });
    // Keep inspection in the same coordinate system as the rendered shapes.
    (svg.querySelector(".slide-content") || svg).append(group);
    return group;
  }
  function svgRect(bounds, className) {
    const element = document.createElementNS(svgNS, "rect");
    ["x", "y", "w", "h"].forEach((key) => element.setAttribute(key === "w" ? "width" : key === "h" ? "height" : key, String(bounds[key])));
    element.setAttribute("rx", "5");
    element.classList.add(className);
    return element;
  }
  function positionCanvas() {
    const { x, y, scale } = ui.transform;
    $("canvas-content").style.transform = `translate(${x}px,${y}px) scale(${scale})`;
    $("zoom-value").value = scale < .01 ? "<1%" : `${Math.round(scale * 100)}%`;
  }
  function fitCanvas(contentOnly = false) {
    if (!ui.viewport) return;
    const canvas = $("canvas");
    const inset = canvas.clientWidth < 500 ? 24 : 64;
    let { w, h } = ui.viewport;
    let x = 0, y = 0;
    const group = contentOnly && $("canvas-content").querySelector(".slide-content");
    if (group) {
      // Both boxes include the current pan, zoom and slide transform.
      const frame = group.ownerSVGElement.getBoundingClientRect();
      const bounds = group.getBoundingClientRect();
      const units = w / frame.width;
      x = (bounds.left - frame.left) * units;
      y = (bounds.top - frame.top) * units;
      w = bounds.width * units;
      h = bounds.height * units;
      if (!(w > 0 && h > 0)) return;
    }
    const scale = Math.min(Math.max(1, canvas.clientWidth - inset) / w, Math.max(1, canvas.clientHeight - 36) / h, group ? 6 : 1.35);
    ui.minScale = Math.min(0.03, scale);
    ui.transform = { scale, x: (canvas.clientWidth - w * scale) / 2 - x * scale, y: (canvas.clientHeight - h * scale) / 2 - y * scale };
    positionCanvas();
  }
  function zoom(factor, point) {
    if (!ui.viewport) return;
    const canvas = $("canvas");
    const anchor = point || { x: canvas.clientWidth / 2, y: canvas.clientHeight / 2 };
    const old = ui.transform.scale;
    const scale = Math.min(6, Math.max(ui.minScale || 0.03, old * factor));
    ui.transform.x = anchor.x - (anchor.x - ui.transform.x) * scale / old;
    ui.transform.y = anchor.y - (anchor.y - ui.transform.y) * scale / old;
    ui.transform.scale = scale;
    positionCanvas();
  }
  function selectNode(id) {
    if (!canInspect()) return;
    ui.selected = id;
    ui.issue = null;
    switchPanel("insights");
    drawOverlay(); renderSelection(); markFinding();
    $("selection-panel").scrollIntoView({ block: "nearest", behavior: "smooth" });
  }
  function renderSelection() {
    const selected = canInspect() ? (currentSlide()?.nodes || []).find((item) => item.id === ui.selected) : null;
    $("selection-panel").hidden = !selected;
    if (!selected) return;
    $("selection-title").textContent = selected.label || selected.id;
    $("selection-kind").textContent = `${selected.kind} · ${selected.id}`;
    const bounds = rect(selected.bounds);
    const metrics = $("selection-metrics");
    metrics.replaceChildren();
    if (bounds) [["Width", `${format(bounds.w)} px`], ["Height", `${format(bounds.h)} px`], ["X position", `${format(bounds.x)} px`], ["Y position", `${format(bounds.y)} px`]].forEach(([label, value]) => {
      const metric = node("div", "metric"); metric.append(node("span", "", label), node("strong", "", value)); metrics.append(metric);
    });
    const spacing = currentSlide()?.spacing || {};
    const padding = (spacing.nodes || []).find((item) => item.id === selected.id);
    const details = $("selection-spacing");
    details.replaceChildren();
    if (padding?.content_padding) {
      const list = node("div", "spacing-list");
      list.append(node("h3", "", "Content padding · top / right / bottom / left"));
      const p = node("p"); p.append(node("strong", "", ["top", "right", "bottom", "left"].map((side) => format(padding.content_padding[side])).join(" / ") + " px")); list.append(p); details.append(list);
    }
    const nearest = (spacing.pairs || []).filter((pair) => pair.a === selected.id || pair.b === selected.id).sort((a, b) => finite(a.distance) - finite(b.distance)).slice(0, 3);
    if (nearest.length) {
      const list = node("div", "spacing-list");
      list.append(node("h3", "", "Space to nearby shapes · outer bounds"));
      nearest.forEach((pair) => {
        const p = node("p");
        p.append(node("span", "", pair.a === selected.id ? pair.b : pair.a), node("strong", "", pair.overlap ? "Overlapping" : `${format(pair.distance)} px`));
        p.title = `Horizontal gap: ${format(pair.gap_x)} px; vertical gap: ${format(pair.gap_y)} px. Required axis clearance: ${format(spacing.required_clearance)} px.`;
        list.append(p);
      });
      details.append(list);
    }
    $("selection-source").textContent = selected.line ? `View source · line ${selected.line} ↗` : "View source ↗";
    $("selection-excerpt").textContent = selected.source || "Source location unavailable.";
    $("selection-source").onclick = () => { switchPanel("source"); focusSource(selected.line); };
  }
  function renderFindings() {
    const list = $("findings-list");
    list.replaceChildren();
    const issues = currentSlide()?.issues || ui.state?.issues || [];
    if (!issues.length) {
      const clear = node("div", "all-clear");
      clear.append(node("span", "clear-mark", ui.state?.valid ? "✓" : "…"), node("strong", "", ui.state?.valid ? "No findings on this slide" : "Waiting for valid source"));
      list.append(clear);
      return;
    }
    for (const [category, title] of [["structural", "Blocks export"], ["readability", "Readability"], ["style", "Style"]]) {
      const groupIssues = issues.filter((issue) => (issue.category || (issue.severity === "hint" ? "style" : "structural")) === category);
      if (!groupIssues.length) continue;
      const group = node("section", `finding-group ${category}`);
      const heading = node("h3"); heading.append(node("i", "group-dot"), node("span", "", title), node("span", "group-count", groupIssues.length)); group.append(heading);
      groupIssues.forEach((issue) => {
        const card = node("article", `finding-card${ui.issue === issue.id ? " active" : ""}`);
        const main = node("button", "finding-main"); main.type = "button";
        main.append(node("span", "finding-title", issue.message || issue.code), node("span", "finding-detail", issue.fix || "Select to inspect the affected geometry."));
        const meta = node("span", "finding-meta");
        const ids = Object.keys(issue.geometry?.bounds || {});
        ids.slice(0, 3).forEach((id) => meta.append(node("span", "", id)));
        if (!ids.length && issue.code) meta.append(node("span", "", issue.code));
        main.append(meta);
        card.dataset.issue = issue.id;
        const affected = [...new Set([...(issue.nodes || []), ...ids])].map(id => currentSlide()?.nodes.find(n => n.id === id)).filter(Boolean);
        const line = issue.line || affected[0]?.line;
        main.addEventListener("click", () => {
          if (!canInspect() || (!affected.length && !issue.geometry)) {
            switchPanel("source"); focusSource(line);
            return;
          }
          ui.issue = issue.id; ui.selected = affected[0]?.id || null;
          drawOverlay(); renderSelection(); markFinding();
          if (ui.selected) $("selection-panel").scrollIntoView({ block: "nearest" });
        });
        card.append(main);
        const repairs = (issue.repairs || []).filter(repair => repair.properties && Object.keys(repair.properties).length && repair.properties.overlap !== "allow");
        const actions = node("div", "finding-actions");
        if (repairs.length) {
          const button = node("button", "text-button review-repair");
          button.append(icon("spark"), node("span", "", "Review a repair"));
          button.disabled = ui.busy || ui.draftDirty || Boolean(ui.state.file_error);
          button.addEventListener("click", () => chooseRepair(issue, repairs));
          actions.append(button);
        }
        if (line) {
          const source = node("button", "text-button", `Line ${line} ↗`);
          source.onclick = () => { switchPanel("source"); focusSource(line); };
          actions.append(source);
        }
        if (actions.childElementCount) card.append(actions);
        group.append(card);
      });
      list.append(group);
    }
  }
  function markFinding() {
    document.querySelectorAll(".finding-card").forEach(card => card.classList.toggle("active", card.dataset.issue === ui.issue));
  }
  function switchPanel(panel) {
    for (const name of ["insights", "source"]) {
      const active = panel === name;
      $(`${name}-tab`).setAttribute("aria-selected", String(active));
      $(`${name}-tab`).tabIndex = active ? 0 : -1;
      $(`${name}-panel`).hidden = !active;
    }
  }
  function updateCursor() {
    const editor = $("source-editor");
    const text = editor.value, caret = editor.selectionStart;
    let line = 1, start = 0;
    while (start < caret) {
      const end = text.indexOf("\n", start);
      if (end === -1 || end >= caret) break;
      start = end + 1;
      line++;
    }
    $("cursor-position").textContent = `Line ${line}, column ${caret - start + 1}`;
  }
  function focusSource(line) {
    const editor = $("source-editor");
    if (!line || ui.draftDirty) { editor.focus(); return; }
    const lines = editor.value.split("\n");
    const index = Math.max(0, Math.min(lines.length - 1, finite(line, 1) - 1));
    const start = lines.slice(0, index).reduce((sum, text) => sum + text.length + 1, 0);
    editor.focus(); editor.setSelectionRange(start, start + lines[index].length);
    editor.scrollLeft = 0;
    const lineHeight = parseFloat(getComputedStyle(editor).lineHeight);
    let offset = index * lineHeight;
    if (index && $("wrap-lines").checked) {
      // Measure just the preceding lines using the editor's actual wrap width.
      const probe = editor.cloneNode(false);
      probe.removeAttribute("id");
      probe.style.cssText = `position:fixed;visibility:hidden;width:${editor.clientWidth}px;height:0;min-height:0;border:0;padding-block:0;overflow:hidden`;
      probe.value = editor.value.slice(0, start - 1);
      document.body.append(probe);
      offset = probe.scrollHeight;
      probe.remove();
    }
    editor.scrollTop = Math.max(0, offset - editor.clientHeight / 3);
  }
  async function saveSource() {
    if (ui.busy || !ui.draftDirty || ui.conflict || ui.state?.file_error) return;
    ui.busy = true; requestOrder.beginWrite(); renderControls();
    $("source-feedback").classList.remove("error"); $("source-feedback").textContent = "Saving and checking the scene…";
    const source = $("source-editor").value;
    try {
      const state = await request("/api/source", { revision: ui.sourceRevision, source });
      // Adopt the saved baseline without rewriting newer typing or moving the caret.
      ui.baseline = state.source;
      ui.sourceRevision = state.revision;
      ui.draftDirty = $("source-editor").value !== source;
      receive(state);
      $("source-feedback").textContent = ui.draftDirty ? "Saved the submitted edit. Your latest changes are still unsaved." : state.valid ? "Saved. Your preview is up to date." : "Saved. Review the source findings to restore the preview.";
    } catch (error) {
      $("source-feedback").classList.add("error"); $("source-feedback").textContent = error.message;
      if (error.status === 409) { ui.conflict = true; refresh(); }
    } finally { ui.busy = false; requestOrder.finishWrite(); renderControls(); renderHealth(); if (ui.refreshAgain) { ui.refreshAgain = false; refresh(); } }
  }
  function showDiff(before, after) {
    const a = String(before || "").split("\n"), b = String(after || "").split("\n");
    let first = 0, suffix = 0;
    while (first < a.length && first < b.length && a[first] === b[first]) first++;
    while (suffix < a.length - first && suffix < b.length - first && a[a.length - 1 - suffix] === b[b.length - 1 - suffix]) suffix++;
    const from = Math.max(0, first - 3);
    const aEnd = Math.min(a.length, a.length - suffix + 3), bEnd = Math.min(b.length, b.length - suffix + 3);
    [[a, $("diff-before"), aEnd, "removed"], [b, $("diff-after"), bEnd, "added"]].forEach(([lines, pre, end, className]) => {
      pre.replaceChildren();
      for (let i = from; i < end; i++) {
        const changed = i >= first && i < lines.length - suffix;
        const row = node("span", `diff-line${changed ? ` ${className}` : ""}`);
        row.append(node("span", "diff-number", i + 1), document.createTextNode(lines[i] || " "));
        pre.append(row);
      }
    });
  }
  function showMoves(moves) {
    const list = $("repair-moves-list");
    list.replaceChildren();
    $("repair-moves").hidden = !moves.length;
    $("repair-moves").open = moves.length <= 4;
    $("repair-moves-summary").textContent = `${moves.length} ${moves.length === 1 ? "shape changes" : "shapes change"} position or size`;
    const signed = (value) => `${finite(value) > 0 ? "+" : ""}${format(value)}`;
    moves.forEach((move) => {
      const row = node("div", "repair-move");
      const label = node("div");
      label.append(node("strong", "", move.target), node("span", "", `Slide ${move.slide_index || 1}`));
      const geometry = node("div");
      geometry.append(node("strong", "", `Δx ${signed(move.dx)} px · Δy ${signed(move.dy)} px`));
      const before = rect(move.before), after = rect(move.after);
      if (before && after) geometry.append(node("span", "", `${format(before.x)}, ${format(before.y)} → ${format(after.x)}, ${format(after.y)}${before.w !== after.w || before.h !== after.h ? ` · ${format(before.w)} × ${format(before.h)} → ${format(after.w)} × ${format(after.h)} px` : ""}`));
      row.append(label, geometry); list.append(row);
    });
  }
  function chooseRepair(issue, repairs) {
    const options = $("repair-options");
    const revision = ui.state.revision;
    options.replaceChildren(...repairs.map(repair => {
      const properties = Object.entries(repair.properties).map(([key, value]) => `${key}=${value}`).join(" ");
      return node("option", "", `${repair.target} · ${properties}`);
    }));
    $("repair-choice").hidden = repairs.length < 2;
    options.onchange = () => {
      if (revision === ui.state.revision) previewRepair(issue, repairs[options.selectedIndex]);
    };
    previewRepair(issue, repairs[0]);
  }
  async function previewRepair(issue, repair) {
    if (ui.busy || ui.draftDirty) return;
    ui.proposal = null;
    const sequence = ++ui.proposalSequence;
    $("repair-title").textContent = "Review suggested repair";
    $("repair-description").textContent = repair.reason || issue.fix || issue.message;
    $("repair-verification").className = "repair-verification";
    $("repair-verification").textContent = "Rebuilding the scene and checking this adjustment…";
    $("repair-error").textContent = "";
    $("apply-repair").disabled = true;
    $("diff-before").textContent = ""; $("diff-after").textContent = "";
    showMoves([]);
    if (!$("repair-dialog").open) $("repair-dialog").showModal();
    $("repair-options").disabled = true;
    const revision = ui.state.revision;
    try {
      const result = await request("/api/repair/preview", { revision, slide_index: issue.slide_index || currentSlide()?.index || ui.slide + 1, target: repair.target, properties: repair.properties, issue_id: issue.id });
      if (!$("repair-dialog").open || sequence !== ui.proposalSequence) return;
      ui.proposal = { ...result, revision };
      showDiff(result.before_source, result.after_source);
      showMoves(result.moves || []);
      const changed = revision !== ui.state.revision || Boolean(ui.state.file_error);
      const verified = result.applicable && !changed;
      $("repair-verification").classList.toggle("verified", verified);
      const reasons = (result.reasons || []).map(String).join(" ");
      $("repair-verification").textContent = verified ? `Verified against the scene. Visual score ${format(result.before_score)} → ${format(result.after_score)}.${reasons ? ` ${reasons}` : ""}` : reasons || "This adjustment did not pass verification. Your source remains unchanged.";
      if (changed) $("repair-error").textContent = "The source changed during verification. Close this review and request a fresh suggestion.";
      $("apply-repair").disabled = !verified;
    } catch (error) {
      if (!$("repair-dialog").open || sequence !== ui.proposalSequence) return;
      $("repair-verification").textContent = "Sceno could not verify this edit.";
      $("repair-error").textContent = error.message;
      if (error.status === 409) refresh();
    } finally {
      if (sequence === ui.proposalSequence) $("repair-options").disabled = revision !== ui.state.revision || Boolean(ui.state.file_error);
    }
  }
  async function applyRepair() {
    if (!ui.proposal?.applicable || ui.busy || ui.proposal.revision !== ui.state.revision) return;
    $("repair-options").disabled = true;
    ui.busy = true; requestOrder.beginWrite(); $("apply-repair").disabled = true; renderControls();
    try {
      const state = await request("/api/repair/apply", { revision: ui.proposal.revision, proposal_id: ui.proposal.id });
      receive(state); $("repair-dialog").close(); toast("Repair saved. Use Undo change to restore the previous file.");
    } catch (error) { $("repair-error").textContent = error.message; if (error.status === 409) refresh(); }
    finally { ui.busy = false; requestOrder.finishWrite(); renderControls(); renderHealth(); if (ui.refreshAgain) { ui.refreshAgain = false; refresh(); } }
  }
  async function undo() {
    if (!ui.state?.undo_available || ui.busy || ui.draftDirty) return;
    ui.busy = true; requestOrder.beginWrite(); renderControls();
    try { receive(await request("/api/undo", { revision: ui.state.revision })); toast("Change undone. The previous source is restored."); }
    catch (error) { toast(error.message); if (error.status === 409) refresh(); }
    finally { ui.busy = false; requestOrder.finishWrite(); renderControls(); renderHealth(); if (ui.refreshAgain) { ui.refreshAgain = false; refresh(); } }
  }
  async function download(formatName) {
    if (!ready() || ui.draftDirty || ui.busy) return;
    setExportMenu(false);
    toast(`Preparing your ${formatName === "slides" ? "slide deck" : formatName.toUpperCase()}…`);
    try {
      const response = await request(`/api/export?format=${encodeURIComponent(formatName)}&slide=${ui.slide + 1}&revision=${encodeURIComponent(ui.state.revision)}`, undefined, true);
      const blob = await response.blob();
      const url = URL.createObjectURL(blob);
      const disposition = response.headers.get("Content-Disposition") || "";
      const filename = disposition.match(/filename="([^"]+)"/)?.[1] || `${String(ui.state.filename || "diagram").split(/[\\/]/).pop().replace(/\.kdl$/i, "")}.${["slides", "walkthrough"].includes(formatName) ? formatName + ".html" : formatName}`;
      const link = node("a"); link.href = url; link.download = filename; document.body.append(link); link.click(); link.remove();
      setTimeout(() => URL.revokeObjectURL(url), 10000);
      toast("Your download is ready.");
    } catch (error) { toast(error.status === 409 ? "The file changed before export. The preview is refreshing; try the download again." : error.message); if (error.status === 409) refresh(); }
  }
  function setExportMenu(open) { $("export-options").hidden = !open; $("export-toggle").setAttribute("aria-expanded", String(open)); }

  const storedTheme = localStorage.getItem("sceno-theme");
  document.documentElement.dataset.theme = storedTheme || (matchMedia("(prefers-color-scheme: dark)").matches ? "dark" : "light");
  $("theme-toggle").addEventListener("click", () => { const theme = document.documentElement.dataset.theme === "dark" ? "light" : "dark"; document.documentElement.dataset.theme = theme; localStorage.setItem("sceno-theme", theme); });
  $("export-toggle").addEventListener("click", () => setExportMenu($("export-options").hidden));
  document.querySelectorAll("[data-export]").forEach((button) => button.addEventListener("click", () => download(button.dataset.export)));
  document.addEventListener("click", (event) => { if (!event.target.closest(".export-menu")) setExportMenu(false); });
  document.addEventListener("keydown", (event) => { if (event.key === "Escape") setExportMenu(false); });
  $("insights-tab").addEventListener("click", () => switchPanel("insights"));
  $("source-tab").addEventListener("click", () => switchPanel("source"));
  $("wrap-lines").addEventListener("change", () => $("source-editor").classList.toggle("wrapped", $("wrap-lines").checked));
  $("source-editor").addEventListener("selectionchange", updateCursor);
  document.querySelector(".inspector-tabs").addEventListener("keydown", (event) => {
    if (!["ArrowLeft", "ArrowRight", "Home", "End"].includes(event.key)) return;
    event.preventDefault();
    const panel = event.key === "Home" ? "insights" : event.key === "End" ? "source" : $("insights-tab").getAttribute("aria-selected") === "true" ? "source" : "insights";
    switchPanel(panel); $(`${panel}-tab`).focus();
  });
  $("clear-selection").addEventListener("click", () => { ui.selected = ui.issue = null; drawOverlay(); renderSelection(); markFinding(); });
  $("save-source").addEventListener("click", saveSource);
  $("source-editor").addEventListener("input", () => {
    const dirty = ui.conflict || $("source-editor").value !== ui.baseline;
    if (dirty === ui.draftDirty) return;
    ui.draftDirty = dirty;
    $("source-feedback").classList.remove("error");
    $("source-feedback").textContent = dirty ? "Unsaved changes." : "No changes.";
    renderControls(); renderHealth();
  });
  $("source-editor").addEventListener("keydown", (event) => {
    if (event.key === "Escape") { event.preventDefault(); $("source-tab").focus(); return; }
    if ((event.metaKey || event.ctrlKey) && (event.key === "Enter" || event.key.toLowerCase() === "s")) { event.preventDefault(); saveSource(); }
    if (event.key === "Tab" && !event.shiftKey && !event.target.readOnly) {
      event.preventDefault(); const editor = event.target; editor.setRangeText("  ", editor.selectionStart, editor.selectionEnd, "end"); editor.dispatchEvent(new Event("input"));
    }
  });
  $("reload-source").addEventListener("click", () => { if (!ui.state) return; setSource(ui.state.source || "", ui.state.revision); renderControls(); renderHealth(); updateCursor(); $("source-feedback").textContent = "Latest file loaded. Your previous draft was discarded."; });
  $("undo-repair").addEventListener("click", undo);
  $("close-repair").addEventListener("click", () => $("repair-dialog").close());
  $("cancel-repair").addEventListener("click", () => $("repair-dialog").close());
  $("apply-repair").addEventListener("click", applyRepair);
  $("repair-dialog").addEventListener("close", () => { ui.proposal = null; ui.proposalSequence++; });
  $("zoom-in").addEventListener("click", () => zoom(1.2));
  $("zoom-out").addEventListener("click", () => zoom(1 / 1.2));
  $("zoom-fit").addEventListener("click", () => fitCanvas());
  $("zoom-content").addEventListener("click", () => fitCanvas(true));
  $("canvas").addEventListener("wheel", (event) => {
    if (!ui.viewport) return;
    event.preventDefault(); const box = $("canvas").getBoundingClientRect();
    zoom(Math.exp(-event.deltaY * .0015), { x: event.clientX - box.left, y: event.clientY - box.top });
  }, { passive: false });
  $("canvas").addEventListener("keydown", (event) => {
    if (["+", "="].includes(event.key)) { event.preventDefault(); zoom(1.2); }
    if (event.key === "-") { event.preventDefault(); zoom(1 / 1.2); }
    if (event.key === "0") { event.preventDefault(); fitCanvas(); }
  });
  $("canvas").addEventListener("pointerdown", (event) => {
    if (event.button !== 0 || !ui.viewport) return;
    ui.drag = { id: event.pointerId, startX: event.clientX, startY: event.clientY, x: ui.transform.x, y: ui.transform.y, moved: false };
    if (!event.target.closest(".hit-target")) $("canvas").setPointerCapture(event.pointerId);
  });
  $("canvas").addEventListener("pointermove", (event) => {
    const drag = ui.drag;
    if (!drag || drag.id !== event.pointerId) return;
    const dx = event.clientX - drag.startX, dy = event.clientY - drag.startY;
    if (Math.abs(dx) + Math.abs(dy) > 4) drag.moved = true;
    if (drag.moved) { $("canvas").setPointerCapture(event.pointerId); $("canvas").classList.add("panning"); ui.transform.x = drag.x + dx; ui.transform.y = drag.y + dy; positionCanvas(); }
  });
  function endDrag() { $("canvas").classList.remove("panning"); const drag = ui.drag; setTimeout(() => { if (ui.drag === drag) ui.drag = null; }, 0); }
  $("canvas").addEventListener("pointerup", endDrag);
  $("canvas").addEventListener("pointercancel", endDrag);
  new ResizeObserver(() => { if (ui.viewport) fitCanvas(); }).observe($("canvas"));
  window.addEventListener("beforeunload", (event) => { if (ui.draftDirty) { event.preventDefault(); event.returnValue = ""; } });
  // The event stream sends an initial change on every connection, including
  // reconnects. Start one snapshot request from that event.
  subscribe();
})();
