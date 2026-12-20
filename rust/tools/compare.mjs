// Run from any directory. --record deliberately rewrites the Go reference.
// --check verifies Go has not drifted. --strict fails on any measured difference.
import { spawnSync, execFileSync } from 'node:child_process'
import { readFileSync, writeFileSync, readdirSync, mkdirSync, mkdtempSync, rmSync } from 'node:fs'
import { fileURLToPath } from 'node:url'
import assert from 'node:assert/strict'
process.chdir(fileURLToPath(new URL('../../', import.meta.url)))
const fixture = 'rust/tests/contract.json'
const files = ['examples', 'internal/starter/templates']
  .flatMap((dir) =>
    readdirSync(dir, { recursive: true })
      .filter((f) => f.endsWith('.kdl'))
      .map((f) => dir + '/' + f),
  )
  .sort()
const cases = {
  collision: 'diagram layout=free {\n shape box a "A" x=10 y=10\n shape box b "B" x=20 y=20\n}',
  overlapOrder:
    'diagram layout=free {\n shape box a "A" x=10 y=10\n shape box b "B" x=20 y=20 overlap=allow allowOverlap=false\n}',
  independent:
    'diagram layout=free {\n shape box a "A" x=10 y=10\n shape box b "B" x=20 y=20\n shape box c "C" x=400 y=10\n shape box d "D" x=410 y=20\n}',
  tokens:
    'diagram {\n subtitle "Multiple styles and spaces stay aligned when text is measured in fractional pixels"\n code c "main.go" lang=go source="func f() { var a = 1; var b = 2; var c = 3; var d = 4; var e = 5; return \\"ok\\" } // end"\n shape box a "A" subtitle="Multiple styles and spaces" below=c\n}\n',
  cycle: 'diagram {\n shape box a "A" rightOf=b\n shape box b "B" below=a\n}',
  unknown: 'diagram {\n shape box a "A" rigtOf=b\n}',
  limit: 'diagram {\n shape box a "A" at=10001,0\n}',
  missing: 'diagram {\n shape box a "A"\n edge a -> b\n}',
  slide:
    'diagram {\n slide "First" {\n shape box a "A"\n }\n slide "Second" {\n shape box b "B" below=a\n }\n}',
  url: 'diagram {\n shape box a "https://example.org"\n}',
}
mkdirSync('output', { recursive: true })
const tmp = mkdtempSync('output/contract-')
const go = './output/sceno-go',
  rust = './rust/target/release/sceno'
function run(bin, command, file, ...args) {
  if (bin === rust && command !== 'render') args = ['--compact']
  const res = spawnSync(bin, [command, '-i', file, ...args], {
    encoding: 'utf8',
    maxBuffer: 32 * 1024 * 1024,
  })
  if (res.error || ![0, 1, 2].includes(res.status)) throw res.error ?? Error(file + ': ' + res.stderr)
  if (command === 'render') {
    assert.equal(res.status, 0, res.stderr)
    return
  }
  return { ...JSON.parse(res.stdout), exit: res.status }
}
function rustGeometry(slide) {
  const routes = slide.edges.map((e) => ({
    points: e.points.map((p) => [p.x, p.y]),
    label: e.label_rect ? [e.label_rect.x, e.label_rect.y, e.label_rect.w, e.label_rect.h] : null,
  }))
  const interiors = Object.fromEntries(
    slide.nodes
      .filter((n) => n.interior)
      .map((n) => {
        const i = n.interior
        return [
          n.id,
          [
            i.writable_x,
            i.writable_y,
            i.writable_w,
            i.writable_h,
            i.font_size,
            i.title_x,
            i.title_start_y,
            i.subtitle_y,
            i.icon_x,
            i.icon_y,
          ],
        ]
      })
      .sort(([a], [b]) => (a < b ? -1 : a > b ? 1 : 0)),
  )
  return { routes, interiors }
}
// Preserve subpixel positions without recording floating-point roundoff.
const precision = (_, v) => (typeof v === 'number' ? Math.round(v * 1e6) / 1e6 : v)
function capture(bin) {
  const inputs = [...files, ...Object.keys(cases)].map((id) => {
    const file = cases[id] ? tmp + '/' + id + '.kdl' : id
    if (cases[id]) writeFileSync(file, cases[id])
    return { id, file, v: run(bin, 'validate', file, '--json') }
  })
  const geometry =
    bin === go
      ? JSON.parse(
          execFileSync(
            'go',
            ['run', 'rust/tools/geometry.go', ...inputs.filter(({ v }) => v.ok).map(({ file }) => file)],
            { encoding: 'utf8' },
          ),
        )
      : null
  const out = {}
  for (const { id, file, v } of inputs) {
    const issues = (arr) =>
      (arr ?? []).map((i) => [
        i.code,
        i.slide_index || 0,
        ...(i.repairs ?? []).map((r) => [r.target, r.properties]),
      ])
    const entry = (out[id] = {
      source: cases[id],
      ok: v.ok,
      exit: v.exit,
      errors: issues(v.errors),
      warnings: issues(v.warnings),
    })
    if (!v.ok) continue
    const a = run(bin, 'advise', file, '--json')
    entry.score = a.visual_score ?? null
    const d = run(bin, 'describe', file, '--json')
    const base = tmp + '/' + Object.keys(out).length
    run(bin, 'render', file, '-o', base, '-format', 'svg')
    entry.slides = d.slides.map((s, i) => {
      const svg = readFileSync(base + (d.slides.length > 1 ? '-' + (i + 1) : '') + '.svg', 'utf8')
      const canvas = svg
        .match(/viewBox="([^"]+)"/)[1]
        .split(/\s+/)
        .map(Number)
      const nodes = Object.fromEntries(
        s.nodes.map((n) => {
          const { x, y, w, h } = n.bounds ?? n.rect
          return [n.id, [n.kind, n.label.replaceAll('\n', ' / '), x, y, w, h]]
        }),
      )
      return {
        canvas,
        text: [...svg.matchAll(/<text x="([^"]+)" y="([^"]+)"[^>]*>([^<]*)<\/text>/g)]
          .filter(([, , , value]) => value.trim())
          .map(([, x, y, value]) => [
            Number(x),
            Number(y),
            value.replaceAll('&#34;', '&quot;').replaceAll('&#39;', '&apos;'),
          ]),
        nodes,
        ...(geometry ? geometry[file][i] : rustGeometry(s)),
        edges: (s.edges ?? []).map((e) => [e.from, e.to, e.label ?? '']),
      }
    })
  }
  return JSON.parse(JSON.stringify(out, precision))
}
try {
  const mode = process.argv[2]
  if (mode === '--record') {
    const data = capture(go)
    for (const f of files) assert.ok(data[f].ok && data[f].score >= 80, f)
    writeFileSync(
      fixture,
      '{\n' +
        Object.entries(data)
          .map(([k, v]) => '  ' + JSON.stringify(k) + ': ' + JSON.stringify(v))
          .join(',\n') +
        '\n}\n',
    )
  } else {
    const expected = JSON.parse(readFileSync(fixture, 'utf8'))
    if (mode === '--check') assert.deepEqual(capture(go), expected)
    else {
      const actual = capture(rust)
      assert.deepEqual(Object.keys(actual), Object.keys(expected))
      let matched = 0,
        total = 0,
        same = 0,
        valid = 0,
        frames = 0,
        count = 0
      for (const [f, a] of Object.entries(actual)) {
        const e = expected[f],
          diffs = new Set()
        if (a.ok && files.includes(f)) valid++
        for (const key of ['source', 'ok', 'exit', 'errors', 'warnings', 'score']) {
          if (JSON.stringify(a[key]) !== JSON.stringify(e[key])) diffs.add(key)
        }
        if (a.slides?.length !== e.slides?.length) diffs.add('slides')
        for (const [i, s] of (e.slides ?? []).entries()) {
          const t = a.slides?.[i]
          count++
          if (JSON.stringify(t?.canvas) === JSON.stringify(s.canvas)) frames++
          else diffs.add('canvas')
          if (JSON.stringify(t?.edges) !== JSON.stringify(s.edges)) diffs.add('edges')
          for (const key of ['routes', 'interiors', 'text']) {
            if (JSON.stringify(t?.[key]) !== JSON.stringify(s[key])) diffs.add(key)
          }
          if (Object.keys(t?.nodes ?? {}).length !== Object.keys(s.nodes).length) diffs.add('nodes')
          for (const [id, n] of Object.entries(s.nodes)) {
            const m = t?.nodes[id]
            total++
            if (!m || n[0] !== m[0] || n[1] !== m[1]) diffs.add('semantics')
            if (m && n.slice(2).every((v, k) => Math.abs(v - m[k + 2]) <= 0.5)) matched++
            else diffs.add('geometry')
          }
        }
        if (!diffs.size) same++
        else console.log(f, [...diffs].join(', '))
      }
      console.log({
        valid,
        files: files.length,
        matched,
        total,
        frames,
        count,
        same,
        cases: Object.keys(actual).length,
      })
      if (mode === '--strict' && same !== Object.keys(expected).length) process.exitCode = 1
    }
  }
} finally {
  rmSync(tmp, { recursive: true, force: true })
}
