import { escape, icon, page, repo, snippet } from "./layout.mjs";

const code = (source, name) => snippet(source, name, true);
const edit = (name, label = "Edit in Studio") =>
  `<a class="link" href="/studio/?example=${name}.kdl">${label} ${icon("open")}</a>`;
const figure = (svg) => `<div class="drawing">${svg}</div>`;
const section = (id, title, body) => ({ id, title, body });
const pathOf = (slug) => (slug ? `/docs/${slug}/` : "/docs/");
// Handbook values use dashes and semicolons. Split them into sentences and
// capitalize the next word, unless it is an identifier such as --force or
// slide=4x3, which must keep its exact spelling.
const identifier = /^(?:-|\S*[=_./:\d])|^\S*[a-z][A-Z]/;
export const sentences = (text) =>
  text.replace(/ — |; /g, ". ").replace(/\. (\S+)/g, (whole, word) =>
    identifier.test(word) ? whole : ". " + word[0].toUpperCase() + word.slice(1),
  );
const plain = (text) => escape(sentences(text));
function definitions(entries) {
  return `<dl>${Object.entries(entries)
    .map(([name, value]) => `<div><dt><code>${escape(name)}</code></dt><dd>${plain(value)}</dd></div>`)
    .join("")}</dl>`;
}

// Build a small visual index with Sceno itself. Each item gets its own filter ID.
function catalog(guide, diagram, icons) {
  const names = icons ? guide.icons : guide.shapes.filter((name) => !name.includes(" "));
  return `<ul class="catalog ${icons ? "icons" : ""}">${names
    .map((name) => {
      const id = (icons ? "icon-" : "shape-") + name;
      // A blank label suppresses the fallback ID painted for an empty label.
      const node = icons
        ? `shape box n " " icon=${name} iconPos=center fill=none stroke=none w=44 h=44`
        : name === "code"
          ? 'code n "go" lang=go source="return 1"'
          : `shape ${name} n "A" stroke=#334d7a`;
      // Frame the symbol itself. The diagram viewport normally includes space
      // for connectors and the icon is centered in its own invisible box.
      const svg = diagram(`diagram padding=4 background=transparent {\n  ${node}\n}`, id, name).replace(
        /viewBox="([^"]+)"/,
        (_, box) => {
          const [x, y, w, h] = box.split(" ").map(Number);
          const width = icons ? 30 : Math.max(50, w - 48);
          const height = icons ? 30 : Math.max(50, h - 48);
          return `viewBox="${x + (w - width) / 2} ${y + (h - height) / 2} ${width} ${height}"`;
        },
      );
      const art = icons ? diagram(
        `diagram style=illustrated background=transparent {\n  shape box n " " icon=${name} fill=none stroke=none\n}`,
        "art-" + name, name,
      ).replace(/viewBox="[^"]+"/, (_, offset, full) => {
        // Crop around the actual measured icon in the transparent card.
        const match = full.match(/translate\(([\d.-]+),([\d.-]+)\) scale\(([\d.]+)\)/);
        if (!match) throw Error("Missing illustrated icon " + name);
        const [, x, y, scale] = match.map(Number);
        const side = 96 * scale + 8;
        return `viewBox="${x - 4} ${y - 4} ${side} ${side}"`;
      }) : "";
      return `<li id="${id}"><a href="#${id}">${svg}${art}<code>${name}</code></a></li>`;
    })
    .join("")}</ul>`;
}

function chapters({ guide, scenes, starter, diagram }) {
  const { services: service, approval, events, illustrated } = Object.fromEntries(scenes.map((scene) => [scene.id, scene]));
  const example = `diagram gap=48 {
  shape box api "API" icon=api
  shape box jobs "Queue" rightOf=api icon=queue
  shape box worker "Worker" below=jobs icon=cpu
  shape cylinder db "Orders" leftOf=worker

  edge api -> jobs
  edge jobs -> worker
  edge worker -> db label="save"
}`;
  const codeExample = `diagram theme=dark slide=16x9 gap=40 {
  slide "Health check" caption="The handler returns before it touches the database." {
    shape box api "API" icon=api at=0,0
    code handler "health.go" lang=go source="func health(w http.ResponseWriter, r *http.Request) {\\n\\tw.WriteHeader(http.StatusOK)\\n}" rightOf=api w=440 h=120
    edge api -> handler label="GET /health"
  }
}`;
  const deck = `diagram slide=16x9 {
  slide "Worker offline" caption="Jobs wait in the queue." meter="Jobs" start=0 end=1200 durationMs=1500 {
    shape box q "Queue"
    shape box w "Offline" rightOf=q
    edge q -> w dashed=true
  }
  slide "Recovery" caption="The worker catches up." meter="Jobs" start=1200 end=0 durationMs=6000 {
    shape box q "Queue"
    shape box w "Online" rightOf=q
    edge q -> w
  }
}`;
  return [
    {
      slug: "",
      group: "Start here",
      title: "Your first diagram",
      description:
        "Draw an order processing system in your browser. Move a service, check the connections and save a diagram you can edit later.",
      sections: [
        section(
          "open",
          "Open the example",
          `<p>In this system an API puts orders in a queue. A worker reads each order and saves it to a database. Open the example with the source already loaded.</p>
          ${figure(service.image)}${edit("services", "Open order processing in Studio")}`,
        ),
        section(
          "edit",
          "Move the database",
          `<p>Sceno reads KDL, a text format where each line describes a shape or connection. The word after the shape type is its ID. Other lines use that ID to refer to it.</p>
          ${code(service.source, "services.kdl")}
          <p>Find <code>below=api</code> on the Orders line. Replace it with <code>rightOf=work</code>. Orders moves to the right of Worker and the save arrow follows it. The score and findings update as you edit.</p>
          <p>You can also select Orders on the canvas, choose <strong>Right of</strong>, select <strong>work</strong> and click <strong>Place</strong>.</p>`,
        ),
        section(
          "save",
          "Save both files",
          `<p>Choose <strong>Export → KDL source</strong> to keep the editable file. Choose <strong>Export → SVG image</strong> for an image you can put in a README. Reloading Studio discards unsaved edits.</p>
          <p>To work directly on a file in your repository, <a href="/docs/install/">install the CLI</a> and open the downloaded file from its folder.</p>
          ${snippet("sceno preview services.kdl")}`,
        ),
      ],
    },
    {
      slug: "install",
      group: "Start here",
      title: "Installation",
      description:
        "Use Studio in a browser or install the command-line tool to work on local files and automate exports.",
      sections: [
        section(
          "browser",
          "Browser and offline Studio",
          `<p><a href="/studio/">Open Studio</a> for the current Rust engine. To work offline, <a href="/studio/" download="sceno-studio.html">download Studio</a> and open the HTML file in a recent browser. The editor, fonts, examples and Morrow compiler are in that file.</p>`,
        ),
        section(
          "release",
          "Install a published release",
          `<p>On macOS or Linux, install Sceno with Homebrew.</p>${snippet("brew install niklas-heer/tap/sceno")}
          <p>You can also download the <a href="${repo}/releases/latest">latest release archive</a> for your system. The <a href="${repo}#install">README</a> covers Arch Linux, Nix and custom installation directories.</p>
          <p>Run <code>sceno version --json</code> to check your installation. Version 0.6.0 introduced the Rust engine, illustrated diagrams, relative placement, walkthroughs and Morrow components. It also added <code>render --slide</code> and <code>-i -</code> for standard input.</p>`,
        ),
        section(
          "rust",
          "Build the Rust CLI",
          `<p>Use stable Rust, Cargo and Git to install from source.</p>
          ${snippet("git clone https://github.com/niklas-heer/sceno.git\ncd sceno\ncargo install --path rust --locked\nsceno version --json")}
          <p>Look for <code>"engine": "rust"</code>. If that field is missing, run <code>command -v sceno</code> to check which executable your shell found.</p>`,
        ),
        section(
          "starter",
          "Start from a template",
          `<p>Choose a template with <code>sceno init --list</code>. The service architecture template produces this diagram.</p>
          ${snippet("sceno init --template service-architecture -o architecture.kdl\nsceno preview architecture.kdl")}
          ${figure(starter)}
          <p>Use a new filename to keep your previous diagram. The <code>--force</code> option replaces an existing file.</p>`,
        ),
      ],
    },
    {
      slug: "studio",
      group: "Start here",
      title: "Studio and local preview",
      description:
        "Studio edits a copy in your browser. The preview command opens the file on disk and watches it for changes.",
      sections: [
        section(
          "studio",
          "Edit a copy in Studio",
          `<p>Choose <strong>Open</strong> to load a KDL file or <strong>Examples</strong> to start from a sample. Click a shape to jump to its source. Studio checks the first edit immediately. If you keep typing while the check runs, the next check uses your latest text.</p>
          <p>Press <kbd>Ctrl</kbd> or <kbd>⌘</kbd> with <kbd>S</kbd> to download your source. The original file stays untouched. While your text is invalid, you can still save the source. Fix the errors to export the drawing.</p>${edit("orders")}`,
        ),
        section(
          "snap",
          "Drag a shape into place",
          `<p>With <strong>Snap</strong> on, drag a shape toward a dashed box. Studio previews the new routing. Drop when you see <strong>Below queue</strong> to write <code>below=queue</code> into the source. The shape will follow the queue if you move it to another grid slot.</p>
          <p>Alignment guides also work with fixed positions. To skip the guides and nudge in four-pixel steps, hold <kbd>Alt</kbd> or turn off <strong>Snap</strong>. Press <kbd>Esc</kbd> to cancel. A red warning means the move is blocked. A rejected drop leaves your source and undo history intact.</p>
          <p>For keyboard placement, focus a shape and press <kbd>Enter</kbd>. Choose a direction and an anchor, then select <strong>Place</strong>. Keep each shape on its own line so Studio can edit it.</p>`,
        ),
        section(
          "traffic",
          "Run a simulation",
          `<p>Choose <strong>Traffic lab</strong> in the toolbar to open a built-in worker pool. Your diagram stays open in the background. <strong>Edit snapshot</strong> brings one frame into Studio as editable KDL. Undo returns to your diagram. Choose <strong>Morrow → Traffic lab step → Use last snapshot input</strong> to inspect the numbers that produced that frame.</p>
          <p><a href="/docs/morrow/#traffic">Learn how to overload the pool and drain the queue.</a></p>`,
        ),
        section(
          "local",
          "Keep your editor open",
          `${snippet("sceno preview architecture.kdl")}
          <p>In the local preview, edit the source and press <kbd>Ctrl</kbd> or <kbd>⌘</kbd> with <kbd>S</kbd> to save it to disk. Select a shape to see its size, gaps and source line. Choose <strong>Fit content</strong> for a closer look at a slide.</p>
          <p>If another editor saves the file, the preview detects the change and keeps your unsaved draft. Check the disk version before saving again. External changes clear pending repairs and undo history.</p>`,
        ),
        section(
          "server",
          "Choose a port",
          `<p>Use a fixed port and keep the browser from opening automatically. Open the local URL printed by the command. Stop preview with <kbd>Ctrl</kbd> + <kbd>C</kbd>.</p>${snippet("sceno preview -i architecture.kdl --port 8080 --no-open")}`,
        ),
      ],
    },
    {
      slug: "kdl",
      group: "Draw diagrams",
      title: "KDL syntax",
      description:
        "Write one statement per line. A diagram contains shapes and edges. A deck groups them into slides.",
      sections: [
        section(
          "basics",
          "Names, labels and edges",
          `${code(approval.source, "approval.kdl")}${figure(approval.image)}${edit("approval")}
          <p>In <code>shape diamond test "Tests pass?"</code>, <code>diamond</code> picks the outline and <code>test</code> names it. The quoted text appears in the diagram. Each ID must be unique within its slide.</p>
          <p>An edge points from the first ID to the second. Use <code>label="yes"</code> for a caption and <code>dashed=true</code> for an optional path. Use <code>//</code> for comments and <code>\\n</code> inside a quoted label for a line break.</p>`,
        ),
        section(
          "diagram",
          "Diagram properties",
          `<p>Put these settings after <code>diagram</code>, before the opening brace. For a dark slide use <code>diagram theme=dark slide=16x9 {</code>.</p>${definitions(guide.diagram_properties)}`,
        ),
        section("shape", "Shape properties", definitions(guide.shape_properties)),
        section("edge", "Edge properties", definitions(guide.edge_properties)),
      ],
    },
    {
      slug: "placement",
      group: "Draw diagrams",
      title: "Layout and placement",
      description:
        "Place a service relative to another one so that labels and arrows still fit when the diagram changes.",
      sections: [
        section(
          "relative",
          "Place shapes by name",
          `${code(example, "layout.kdl")}${figure(diagram(example, "relative", "API, queue, worker and orders arranged in two rows"))}
          <p>Start with one anchor. Use <code>rightOf</code>, <code>leftOf</code>, <code>above</code> or <code>below</code> to take the first free slot in that direction. Use <code>near</code> to try right, below, left and above in order, then search farther out.</p>
          <p>Forward references work. Both shapes need grid positions on the same slide. Avoid cycles such as two boxes each asking to be below the other.</p>`,
        ),
        section(
          "grid",
          "Reserve a grid position",
          `<p>Use <code>at=1,0</code> for the second column of the first row. Both numbers start at zero and go up to 10,000. Numbered positions take priority over relative positions. Keep one placement method per shape.</p>
          <p>Increase <code>gap</code> on the diagram for more space between shapes. Use <code>dx</code> and <code>dy</code> for small adjustments after layout. Check for overlaps after nudging.</p>`,
        ),
        section(
          "fixed",
          "Mix fixed and automatic positions",
          `<p>In <code>layout=hybrid</code> a fixed note can sit outside the main grid. Give it both <code>x</code> and <code>y</code>. In <code>layout=free</code> every shape needs both coordinates.</p>
          ${code('diagram layout=hybrid {\n  shape box api "API"\n  shape box cache "Cache" rightOf=api\n  shape note policy "Expires in 5 min" x=150 y=150\n  edge api -> cache\n}', "cache.kdl")}`,
        ),
      ],
    },
    {
      slug: "shapes",
      group: "Draw diagrams",
      title: "Shapes and icons",
      description:
        "Pick an outline for each service, add a familiar symbol and use color to draw attention to a decision or warning.",
      sections: [
        section(
          "shapes",
          "Shape names",
          `<p>Use these names after <code>shape</code>, except for <a href="#code"><code>code</code></a>, which starts its own statement. Several names share an outline. For example, <code>database</code> and <code>cylinder</code> draw the same storage symbol.</p>${catalog(guide, diagram, false)}`,
        ),
        section(
          "icons",
          "Icon names",
          `<p>Add <code>icon=cloud</code> to a shape. Icons sit beside the label by default. Try <code>iconPos=top</code> to put one above it. On boxes and actors, <a href="#illustrated"><code>style=illustrated</code></a> gives the same icons a larger, full-color design.</p>
          <label class="icon-mode"><input type="checkbox" id="show-art" checked> Show illustrated icons</label>
          ${catalog(guide, diagram, true)}`,
        ),
        section(
          "code",
          "Code blocks",
          `<p>A code block is its own statement. Write <code>code</code>, an ID, a quoted title, a language and the source, as in <code>code snip "main.go" lang=go source="return 1"</code>. Do not write <code>shape code</code>. Use <code>\\n</code> for a line break and <code>\\t</code> for a tab inside <code>source</code>. Set <code>lang</code> to <code>go</code>, <code>json</code>, <code>yaml</code>, <code>bash</code>, <code>kdl</code> or <code>text</code>.</p>
          ${code(codeExample, "health.kdl")}
          <p>Code blocks take the same placement properties as shapes. Set <code>w</code> and <code>h</code> so the longest line fits.</p>`,
        ),
        section(
          "illustrated",
          "Illustrated style",
          `<p>Add <code>style=illustrated</code> to the diagram to draw a large illustration above the label of each box or actor with an icon. It works with the light and dark themes.</p>
          ${code(illustrated.source, "illustrated.kdl")}${figure(illustrated.image)}${edit("illustrated", "Open the illustrated example in Studio")}
          <p>Illustrations exist for icons such as <code>server</code>, <code>cloud</code>, <code>database</code>, <code>queue</code>, <code>box</code>, <code>mail</code>, <code>api</code> and <code>cpu</code>. The other icons appear on illustrated tiles. Other shapes keep their usual small icons. To keep one shape's icon inline, set <code>iconPos=top-left</code> on it.</p>
          <p>Large icons need more room. When trying a style without editing the file, use the same flag with <code>validate</code>, <code>advise</code>, <code>describe</code> and <code>render</code>. Fixed coordinates may need adjusting.</p>
          ${snippet("sceno validate -i services.kdl --style illustrated\nsceno render -i services.kdl --style illustrated -o output/services.svg")}`,
        ),
        section(
          "colors",
          "Colors and themes",
          `<p>Set <code>theme=dark</code> for a dark palette or <code>background=transparent</code> for an overlay. Use <code>fill</code> and <code>stroke</code> on a shape and <code>color</code> on an edge. Quote values with spaces, such as <code>fill="rgb(219 234 254)"</code>.</p>${code(events.source, "events.kdl")}${edit("events")}`,
        ),
      ],
    },
    ...guides(deck, guide),
  ];
}

function guides(deck, guide) {
  return [
    {
      slug: "repairs",
      group: "Draw diagrams",
      title: "Validation and repairs",
      description: "Find the exact overlap, check a proposed move and verify the result before you save a change.",
      sections: [
        section(
          "measure",
          "Read an overlap",
          `<p>In the <a href="/#demo">checkout demo</a>, choose <strong>Show me an overlap</strong>. The yellow note covers part of Orders. The report gives the width and height in pixels of the area they share.</p>
          <p>Expand <strong>Inspect the source and validation report</strong>. Look for <code>geometry.overlap</code> in the JSON. The <code>x</code> and <code>y</code> values locate its top left corner. The <code>w</code> and <code>h</code> values measure the overlap.</p>`,
        ),
        section(
          "verify",
          "Review a move",
          `<p>Choose <strong>Review a repair</strong> to compare the original line with a proposed edit. In Studio, use <strong>Review</strong> under the collision. Sceno checks the proposed edit before you can apply it. A move has to clear the selected collision without introducing or worsening another structural problem.</p>
          <p>Choose <strong>Apply repair</strong> and check for other findings. If neither direction works, increase the gap or move a neighboring shape. Only set <code>overlap=allow</code> if you want the shapes to overlap.</p>`,
        ),
        section(
          "cli",
          "Check a local file",
          `${snippet("sceno validate -i services.kdl --json\nsceno advise -i services.kdl --json")}
          <p>Check <code>ok</code> first. Errors block rendering. Warnings can still flag an arrow behind a shape or a hard-to-read label. Use the <a href="/docs/errors/">diagnostic reference</a> to decide what to change.</p>`,
        ),
      ],
    },
    {
      slug: "exports",
      group: "Present and share",
      title: "Export formats",
      description: "Use SVG for documentation, PNG for a fixed-size image and PDF for a printable deck.",
      sections: [
        section(
          "files",
          "Render an image or PDF",
          `${snippet("sceno render -i services.kdl -o output/services.svg\nsceno render -i services.kdl -format png,pdf -o output/services")}
          <p>Sceno infers the format from a recognized extension. Without one it defaults to PNG. To draw hand-drawn outlines, add <code>--style sketch</code> to the render command. The KDL setting <code>style=sketch</code> selects connector routing. Use <code>--style illustrated</code> or <code>style=illustrated</code> for <a href="/docs/shapes/#illustrated">large icon illustrations</a>.</p>
          <p>A PNG can contain up to 32 million pixels, with at most 32,768 pixels on either side. Use SVG or PDF for larger diagrams.</p>`,
        ),
        section(
          "deck",
          "Export a deck",
          `${snippet("sceno render -i outage.kdl --all -o output/outage\nsceno render -i outage.kdl --slide 2 -o output/recovery.svg")}
          <p><code>--all</code> writes SVG, PNG, PDF, HTML and HTML slides. Each page of the PDF contains one slide. Numbering for <code>--slide</code> starts at 1. Request <a href="/docs/walkthroughs/">walkthrough</a> separately for animated playback.</p>`,
        ),
        section(
          "downloads",
          "Download from Studio",
          `<p>SVG and PNG capture the whole current slide, regardless of zoom. Choose HTML slides for the deck. Export KDL source as well if you plan to make changes later. Use the CLI or local preview for PDF.</p>`,
        ),
      ],
    },
    {
      slug: "walkthroughs",
      group: "Present and share",
      title: "Slides and walkthroughs",
      description:
        "Show how a system changes over time. Each slide becomes a step with an optional caption and moving counter.",
      sections: [
        section(
          "slides",
          "Write a two-step deck",
          `<p>Save this example as <code>outage.kdl</code>. Keep the same IDs for the queue and worker. The dashed connector shows that processing has stopped. When the worker comes back, the counter falls.</p>
          ${code(deck, "outage.kdl")}
          <p>Put every shape and edge inside a slide. A multi-slide deck defaults to 16:9. Use <code>slide=4x3</code> for a 4:3 deck.</p>`,
        ),
        section(
          "timing",
          "Set the counter speed",
          `<p>Use <code>meter</code> with a label and whole-number <code>start</code> and <code>end</code> values between 0 and 1,000,000,000. The counter runs for 3,600 milliseconds by default. Change <code>durationMs</code> to a whole number from 100 to 6,000. It controls the counter, independently of slide navigation.</p>`,
        ),
        section(
          "share",
          "Share one offline file",
          `${snippet("sceno render -i outage.kdl -format walkthrough -o output/outage")}
          <p>Open <code>output/outage.walkthrough.html</code>. Use the arrow keys to step through it, Space to play or pause and Z to zoom. With reduced motion enabled, the counter shows its final value immediately.</p>
          <p>In Studio, open a deck and choose <strong>Walkthrough</strong>. Choose <strong>Export → Walkthrough</strong> to download a copy.</p>
          <a class="button" href="/walkthrough/">${icon("play")} Play the full example</a> <a class="download" href="/walkthrough/" download="worker-outage.walkthrough.html">Download HTML</a>`,
        ),
      ],
    },
    {
      slug: "morrow",
      group: "Present and share",
      title: "Generate diagrams with Morrow",
      description:
        "A Morrow component is a small program that turns input text into editable KDL. Use one to compare scenarios without rewriting every slide.",
      sections: [
        section(
          "traffic",
          "Find the bottleneck in a worker pool",
          `<p><a href="/simulation/">Open Traffic lab</a> and select <strong>Reset</strong> to pause at the starting point. Two workers can handle 2,000 requests per second. At 2,400 incoming requests per second, each press of <strong>+1 s</strong> adds 400 to the queue.</p>
          <p>Enable <strong>Autoscale</strong> and advance another second. The pool can add or remove one worker each second, up to six. Try <strong>Spike</strong> to send 8,000 requests per second. At the default capacity, even six workers fall behind. Raise the capacity per worker or lower incoming traffic to catch up.</p>
          <p><strong>Save HTML</strong> downloads a working copy with the controls, chart and simulation engine. It opens paused and runs offline. <strong>Save KDL</strong> saves a single diagram. In Studio, use <strong>Edit snapshot</strong> instead.</p>
          <p>The <a href="${repo}/blob/main/rust/examples/traffic.mr">Morrow model</a> uses whole requests and one-second steps. It assumes workers start immediately, share the load and never drop a request. It stops if the queue would exceed one billion requests.</p>`,
        ),
        section(
          "outage",
          "Try a longer outage",
          `${edit("worker-outage", "Open the outage example")}
          <p>Choose <strong>Morrow → Worker outage walkthrough</strong>. Change <code>outage</code> from 10 to 30 and select <strong>Generate KDL</strong>. Open <strong>Walkthrough</strong> to compare the recovery times.</p>
          ${snippet("incoming 120\ncapacity 150\noutage 30\nreplicas 2", "Component input")}
          <p>At 120 incoming jobs per minute, 30 minutes offline creates a backlog of 3,600 jobs. One worker finishes 150 per minute, leaving 30 per minute to catch up. That takes 120 minutes. Two extra workers raise the spare capacity to 330 per minute, so the queue clears in 11 minutes.</p>
          <p>This model uses constant rates and rounds up to whole minutes. Set <code>replicas</code> to 1 or 2. Each worker must process jobs faster than they arrive.</p>`,
        ),
        section(
          "script",
          "Generate KDL from the CLI",
          `<p>Run these commands from the <a href="${repo}/tree/main/rust/examples">Sceno repository</a> root. Edit the input file to try different rates.</p>
          ${snippet("sceno expand -i rust/examples/worker-outage.mr --data rust/examples/worker-outage.input > outage.kdl\nsceno preview outage.kdl")}
          <p>If the component generates invalid KDL, use <code>--raw</code> to inspect the source. Sceno still returns an error. Check the generated KDL with <code>sceno validate</code>.</p>`,
        ),
        section(
          "custom",
          "Write a component",
          `<p>In Studio, open <strong>Morrow</strong> and expand <strong>Edit component code</strong>. A component exports an <code>expand</code> function. Its input and output are strings. Replace the code with this example, then generate the diagram.</p>
          ${snippet('pub fn expand(input: String) -> String {\n  "diagram {\\n  shape box api \\"API\\"\\n}"\n}', "component.mr")}
          <p>The component runs with limits on memory and execution and has no access to the filesystem or network. The exported KDL works on its own.</p>`,
        ),
      ],
    },
    {
      slug: "cli",
      group: "Reference",
      title: "CLI and AI agents",
      description:
        "Use the same geometry that Sceno draws to check a change in a script, a code review or an AI agent session.",
      sections: [
        section(
          "inspect",
          "Inspect before rendering",
          `${snippet("sceno docs guide --json\nsceno validate -i services.kdl --json\nsceno advise -i services.kdl --json\nsceno describe -i services.kdl --json")}
          <p>Start with <code>validate</code>. Read <code>errors</code>, apply one change and run it again. When <code>ok</code> is true, use <code>advise</code> for readability and <code>describe</code> for exact shape positions, connector routes and a text map.</p>
          <p>Use <code>-i -</code> to read KDL from standard input. <code>validate</code> exits with 0 when the diagram is valid. It exits with 1 when the diagram is invalid or the input file cannot be read, and with 2 for a usage error such as an unknown option.</p>`,
        ),
        section(
          "agent",
          "Give an agent a task",
          `${snippet("Add a cache below the API in services.kdl. Keep existing labels.\nRun sceno docs guide --json to check the syntax.\nValidate after each edit. Check the routes with describe --json.\nWhen the layout is clear, export output/services.svg.", "Example request")}
          <p>The layout checks run locally. <code>sceno advise --ai</code> is optional and calls the external command you configure in <code>SCENO_AI_CMD</code>. Check what that command sends before using it on a private diagram.</p>`,
        ),
        section("commands", "Command reference", definitions(guide.commands)),
      ],
    },
    {
      slug: "errors",
      group: "Reference",
      title: "Errors and warnings",
      description:
        "Find a diagnostic code from the validation report. Each entry explains what Sceno measured and how to fix it.",
      sections: Object.entries(guide.error_codes).map(([name, issue]) =>
        section(
          name,
          name,
          `<p>${plain(issue.meaning)}</p><p><strong>Try this</strong> ${plain(issue.fix)}</p>`,
        ),
      ),
    },
  ];
}

// Render every chapter as HTML. Search is an enhancement, not a prerequisite.
export function handbook(inputs) {
  const chaptersList = chapters(inputs);
  const index = [];
  for (const [i, chapter] of chaptersList.entries()) {
    const { slug, title, description, sections, group } = chapter;
    const path = pathOf(slug);
    const links = chaptersList
      .map(
        (item, n) =>
          (item.group !== chaptersList[n - 1]?.group ? `<strong>${item.group}</strong>` : "") +
          `<a href="${pathOf(item.slug)}"${item === chapter ? ' aria-current="page"' : ""}>${item.title}</a>`,
      )
      .join("");
    const current = sections.map(({ id, title }) => `<a href="#${id}">${title}</a>`).join("");
    const content = sections
      .map(({ id, title: heading, body }) => {
        const text = body
          .replace(/<svg[\s\S]*?<\/svg>/g, "")
          .replace(/<\/?span[^>]*>/g, "")
          .replace(/<[^>]+>/g, " ")
          .replaceAll("&quot;", '"')
          .replaceAll("&gt;", ">")
          .replaceAll("&lt;", "<")
          .replaceAll("&nbsp;", " ")
          .replaceAll("&amp;", "&")
          .replace(/\s+/g, " ")
          .trim();
        index.push({ title, heading, href: path + "#" + id, text });
        return `<section><h2 id="${id}"><a href="#${id}">${heading}</a></h2>${body}</section>`;
      })
      .join("");
    const pager = [i - 1, i + 1]
      .map((n) => {
        const next = chaptersList[n];
        return next
          ? `<a href="${pathOf(next.slug)}"><small>${n < i ? "← Previous" : "Next →"}</small>${next.title}</a>`
          : "<span></span>";
      })
      .join("");
    const body = `<div class="manual wrap">
      <aside class="chapters">
        <button id="find" hidden>${icon("search")} Search docs <kbd>/</kbd></button>
        <details open><summary>Chapters</summary><nav aria-label="Chapters">${links}</nav></details>
      </aside>
      <article>
        <span class="label">${group}</span>
        <h1>${title}</h1>
        <p>${description}</p>
        ${content}
        <nav class="pager" aria-label="Adjacent chapters">${pager}</nav>
      </article>
      <nav class="contents" aria-label="On this page"><strong>On this page</strong>${current}</nav>
      <dialog id="search" aria-label="Search documentation">
        <form method="dialog">${icon("search")}<input type="search" placeholder="Search the handbook" aria-label="Search the handbook" autocomplete="off" autofocus><button>Close</button></form>
        <div id="results"></div>
      </dialog>
    </div>`;
    inputs.write(path + "index.html", page({ path, title: title + " | Sceno docs", description, body, docs: true }));
  }
  inputs.write("docs/search.json", JSON.stringify(index));
  return chaptersList.map(({ slug }) => pathOf(slug));
}
