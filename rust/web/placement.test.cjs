const assert = require('node:assert/strict')
const { spawnSync } = require('node:child_process')
const fs = require('node:fs')
const os = require('node:os')
const path = require('node:path')
const test = require('node:test')
const placement = require('./placement.js')

const root = path.resolve(__dirname, '../..')
const engine = [path.join(root, 'rust/target/release/sceno'), path.join(root, 'sceno')].find((f) =>
  fs.existsSync(f),
)
const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'sceno-placement-'))
test.after(() => fs.rmSync(tmp, { recursive: true, force: true }))
const skip = engine ? false : 'build rust/target/release/sceno first'

function validate(source) {
  const file = path.join(tmp, 'input.kdl')
  fs.writeFileSync(file, source)
  const run = spawnSync(engine, ['validate', '-i', file, '--compact'], { maxBuffer: 32 << 20 })
  return JSON.parse(run.stdout)
}
const byId = (slide, id) => slide.nodes.find((n) => n.id === id)
const orders = fs.readFileSync(path.join(root, 'rust/examples/orders.kdl'), 'utf8')

// A small hand-made report: three grid shapes in one row, a frame and a fixed note.
function box(id, column, row, x, y, props = {}, extra = {}) {
  return { id, kind: 'box', props, line: 0, column, row, rect: { x, y, w: 100, h: 50 }, ...extra }
}
function sample() {
  const nodes = [
    box('a', 0, 0, 40, 100),
    box('b', 1, 0, 220, 100, { rightOf: 'a' }),
    box('c', 2, 0, 400, 100, { rightOf: 'b' }),
    box('d', 0, 1, 40, 190, { below: 'a' }),
    box('note', 0, 0, 600, 300, { x: '600', y: '300' }),
  ]
  nodes.forEach((n, i) => (n.line = i + 2))
  return { layout: 'hybrid', gap: 40, nodes, edges: [] }
}

test('anchors exclude the shape, its dependents, fixed shapes, frames and free layouts', () => {
  const slide = sample()
  assert.deepEqual(
    placement.anchors(slide, byId(slide, 'b')).map((n) => n.id),
    ['a', 'd'],
  )
  assert.deepEqual(
    placement.anchors(slide, byId(slide, 'd')).map((n) => n.id),
    ['a', 'b', 'c'],
  )
  slide.nodes.push(box('lane', 0, 0, 0, 0, {}, { kind: 'lane' }))
  byId(slide, 'd').props.parent = 'lane'
  assert.equal(placement.anchors(slide, byId(slide, 'lane')).length, 0)
  assert.ok(!placement.anchors(slide, byId(slide, 'c')).some((n) => n.id === 'lane'))
  assert.deepEqual(placement.anchors({ ...slide, layout: 'free' }, byId(slide, 'c')), [])
})

test('relation IDs are quoted only when the lexer would read another value', () => {
  assert.equal(placement.formatId('api'), 'api')
  assert.equal(placement.formatId('api-v2.edge_1'), 'api-v2.edge_1')
  for (const id of ['true', 'false', 'inf', 'NaN', '12', 'a b', 'x"y', 'a->b'])
    assert.equal(placement.formatId(id), JSON.stringify(id))
})

test('rewrite edits one line and keeps comments, quotes, tabs and CRLF', () => {
  const node = { id: 'b', line: 3 }
  const slide = { nodes: [{ id: 'a', line: 2 }, node], edges: [] }
  const text =
    'diagram {\r\n\tshape box a "A"\r\n\tshape box b\t"URL // dx=9 \\" rightOf=x"\tdx=4 rightOf=a\tdy=8 // keep dx=1\r\n}\r\n'
  const out = placement.rewrite(text, slide, node, placement.POSITION_KEYS, 'below=a')
  assert.equal(
    out,
    'diagram {\r\n\tshape box a "A"\r\n\tshape box b\t"URL // dx=9 \\" rightOf=x" below=a // keep dx=1\r\n}\r\n',
  )
  // A trailing comment gets one separating space; removal alone keeps other spacing.
  const tight = 'diagram {\n shape box a "A"\n shape box b "B" x=220 y=10//keep\n}'
  assert.match(placement.rewrite(tight, slide, node, ['x', 'y'], 'x=196 y=10'), /"B" x=196 y=10 \/\/keep\n/)
  assert.equal(
    placement.rewrite('diagram {\n shape box a "A"\n shape box b "B" dx=4  \n}', slide, node, ['dx'], ''),
    'diagram {\n shape box a "A"\n shape box b "B"  \n}',
  )
  // Duplicate keys are all removed; an unchanged line returns the same text.
  assert.equal(
    placement.rewrite('x\n\nshape box b dx=1 dx=2', slide, node, ['dx'], 'dx=3'),
    'x\n\nshape box b dx=3',
  )
  assert.equal(placement.rewrite(text, slide, node, ['w'], ''), text)
})

test('rewrite refuses shared, block and stale lines', () => {
  const node = { id: 'b', line: 2 }
  const slide = { nodes: [node], edges: [] }
  const refuse = (text, s = slide, re = /own line/) =>
    assert.throws(() => placement.rewrite(text, s, node, ['dx'], 'dx=4'), re)
  refuse('diagram {\n shape box b "B" edge b -> a\n}')
  refuse('diagram {\n shape frame b "B" {\n}')
  refuse('diagram {\n shape box b "B"; shape box c "C"\n}')
  refuse('diagram {\n shape box b "B"\n}', { nodes: [node, { id: 'c', line: 2 }], edges: [] })
  refuse('diagram {\n shape box b "B"\n}', { nodes: [node], edges: [{ line: 2 }] })
  refuse('diagram {\n shape box a "B"\n}', slide, /source changed/)
  refuse('diagram {', slide, /source changed/)
  refuse('diagram {\n shape box b "B\n}', slide, /unterminated/)
  // Braces, arrows and semicolons inside quotes and comments are text.
  assert.equal(
    placement.rewrite('d\n shape box b "{ -> ; }" // { ; ->', slide, node, ['dx'], 'dx=4'),
    'd\n shape box b "{ -> ; }" dx=4 // { ; ->',
  )
})

test('tiny drags and frames propose no change', () => {
  const slide = sample()
  const none = placement.propose(slide, byId(slide, 'c'), 1, 1, 2)
  assert.deepEqual([none.remove, none.append, none.dx, none.dy], [[], '', 0, 0])
  byId(slide, 'd').props.parent = 'a'
  assert.equal(placement.propose(slide, byId(slide, 'a'), 80, 80, 1).append, '')
})

test('grid shapes away from slots nudge in 4-unit steps and can return home', () => {
  const slide = sample()
  const c = byId(slide, 'c')
  let p = placement.propose(slide, c, 18, 29, 1, false)
  assert.deepEqual([p.dx, p.dy, p.remove, p.append, p.anchor], [20, 28, ['dx', 'dy'], 'dx=20 dy=28', null])
  c.props.dx = '8'
  c.rect.x += 8
  p = placement.propose(slide, c, 0, 30, 1, false)
  assert.equal(p.append, 'dx=8 dy=32')
  // With magnets on, dropping within 6 screen pixels of the slot clears the nudge.
  p = placement.propose(slide, c, -11, 0, 2)
  assert.deepEqual([p.dx, p.remove, p.append], [-8, ['dx', 'dy'], ''])
  p = placement.propose(slide, c, -11, 0, 2, false)
  assert.equal(p.append, 'dx=-4')
})

test('slots snap to clean relations within 16 screen pixels', () => {
  const slide = sample()
  const c = byId(slide, 'c')
  // The free slot below b: column 1 centered, one gap below row 0.
  const slot = { x: 220, y: 100 + 50 + 40 }
  const near = (scale, offset, snap) =>
    placement.propose(slide, c, slot.x - 400 + offset, slot.y - 100 + offset, scale, snap)
  let p = near(1, 10)
  assert.deepEqual(
    [p.direction, p.anchor, p.dx, p.dy, p.append],
    ['below', 'b', slot.x - 400, slot.y - 100, 'below=b'],
  )
  assert.deepEqual(p.remove, placement.POSITION_KEYS)
  assert.deepEqual(p.blocked, [])
  assert.deepEqual(p.guides, [{ x1: 270, y1: 125, x2: 270, y2: 215 }])
  // Screen distance decides: 10 diagram units is 20 px at scale 2.
  assert.equal(near(2, 10).anchor, null)
  assert.equal(near(2, 5).anchor, 'b')
  assert.equal(near(1, 0, false).anchor, null)
})

test('rows also attract top-aligned drops and new columns open two gaps away', () => {
  const slide = sample()
  const d = byId(slide, 'd')
  d.rect.h = 80
  // Right of c is a new column: x = 400 + 100 + 2 * 40. Row 0 centers d at y = 85.
  const p = placement.propose(slide, d, 580 - 40 + 5, 100 - 190 + 3, 1)
  assert.deepEqual([p.direction, p.anchor, p.dx, p.dy], ['rightOf', 'c', 540, 85 - 190])
})

test('occupied slots, own slots and dependents never attract', () => {
  const slide = sample()
  const d = byId(slide, 'd')
  // b's slot is taken: dropping d on it nudges and reports the collision.
  let p = placement.propose(slide, d, 180, -90, 1)
  assert.equal(p.anchor, null)
  assert.deepEqual(p.blocked, ['b'])
  // d already sits below a; a short drag never rewrites it in place.
  p = placement.propose(slide, d, 9, 8, 1)
  assert.deepEqual([p.anchor, p.append], [null, 'dx=8 dy=8'])
  // a cannot move next to b or c, which depend on it.
  for (let x = -300; x <= 600; x += 10)
    for (let y = -200; y <= 300; y += 10) {
      const q = placement.propose(slide, byId(slide, 'a'), x, y, 1)
      assert.ok(!['b', 'c'].includes(q.anchor), x + ',' + y)
    }
})

test('fixed and free shapes stay absolute and align to edges and centers', () => {
  const slide = sample()
  const note = byId(slide, 'note')
  // Top edge 4 units from c's top at scale 1: guides snap it exactly.
  let p = placement.propose(slide, note, -97, -196, 1)
  assert.deepEqual([p.dx, p.dy, p.remove, p.append, p.anchor], [-100, -200, ['x', 'y'], 'x=500 y=100', null])
  assert.ok(p.guides.some((g) => g.y1 === 100 && g.y2 === 100 && g.x1 === 40 && g.x2 === 600))
  assert.ok(p.guides.some((g) => g.x1 === 500 && g.x2 === 500))
  assert.deepEqual(p.blocked, [])
  p = placement.propose(slide, note, -97, -196, 1, false)
  assert.deepEqual([p.append, p.guides], ['x=504 y=104', []])
  p = placement.propose(slide, note, -150, -200, 1)
  assert.deepEqual(p.blocked, ['c'])
  // Free layouts never snap to relations even without coordinates in props.
  const free = { ...sample(), layout: 'free' }
  p = placement.propose(free, byId(free, 'c'), -180, 90, 1)
  assert.equal(p.anchor, null)
  assert.match(p.append, /^x=\d+ y=\d+$/)
})

test('containers and intentional overlaps are not blocked', () => {
  const slide = sample()
  slide.nodes.push(box('zone', 5, 5, 0, 0, {}, { kind: 'lane', rect: { x: 0, y: 0, w: 900, h: 600 } }))
  const note = byId(slide, 'note')
  assert.deepEqual(placement.propose(slide, note, -150, -200, 1).blocked, ['c'])
  byId(slide, 'c').props.allowOverlap = 'true'
  assert.deepEqual(placement.propose(slide, note, -150, -200, 1).blocked, [])
})

test('every proposed slot in orders.kdl validates in Rust and lands near its preview', { skip }, () => {
  const report = validate(orders)
  assert.equal(report.ok, true)
  const slide = report.slides[0]
  const seen = new Map()
  for (const node of slide.nodes)
    for (let x = -900; x <= 900; x += 8)
      for (let y = -400; y <= 400; y += 8) {
        const p = placement.propose(slide, node, x, y, 1)
        if (p.anchor) seen.set(node.id + ' ' + p.append, { node, p })
      }
  assert.ok(seen.size >= 15, 'found ' + seen.size + ' slots')
  const errors = []
  for (const [name, { node, p }] of seen) {
    const source = placement.rewrite(orders, slide, node, p.remove, p.append)
    const changed = source.split('\n').filter((line, i) => line !== orders.split('\n')[i])
    assert.equal(changed.length, 1, name)
    const out = validate(source)
    assert.equal(out.ok, true, name + ': ' + out.errors[0]?.message)
    const moved = byId(out.slides[0], node.id)
    assert.equal(moved.props[p.direction], p.anchor, name)
    // Compare relative to the anchor, because a new first row or column shifts the grid.
    const before = byId(slide, p.anchor).rect,
      after = byId(out.slides[0], p.anchor).rect
    errors.push(
      Math.hypot(
        node.rect.x + p.dx - before.x - (moved.rect.x - after.x),
        node.rect.y + p.dy - before.y - (moved.rect.y - after.y),
      ),
    )
  }
  errors.sort((a, b) => a - b)
  assert.ok(errors[errors.length >> 1] <= 16, 'median preview error ' + errors[errors.length >> 1])
  assert.ok(errors.at(-1) <= 60, 'max preview error ' + errors.at(-1))
})

test('nudges and absolute moves round-trip through Rust with comments and CRLF', { skip }, () => {
  const text = 'diagram {\r\n shape box a "A"\r\n shape box b "URL // dx=9" rightOf=a // keep me\r\n}\r\n'
  let slide = validate(text).slides[0]
  let p = placement.propose(slide, byId(slide, 'b'), 18, 28, 1, false)
  assert.equal(p.anchor, null)
  let source = placement.rewrite(text, slide, byId(slide, 'b'), p.remove, p.append)
  assert.match(source, /"URL \/\/ dx=9" rightOf=a dx=20 dy=28 \/\/ keep me\r\n/)
  let out = validate(source)
  assert.equal(out.ok, true)
  assert.deepEqual(byId(out.slides[0], 'b').rect.x - byId(slide, 'b').rect.x, 20)

  const free = 'diagram layout=free {\n shape box a "A" x=10 y=10\n shape box b "B" x=220 y=10//keep\n}'
  slide = validate(free).slides[0]
  const a = byId(slide, 'a'),
    b = byId(slide, 'b')
  p = placement.propose(slide, b, a.rect.x - b.rect.x, 0, 1)
  assert.deepEqual(p.blocked, ['a'])
  assert.equal(validate(placement.rewrite(free, slide, b, p.remove, p.append)).ok, false)
  p = placement.propose(slide, b, -24, 0, 1, false)
  source = placement.rewrite(free, slide, b, p.remove, p.append)
  assert.match(source, /"B" x=196 y=10 \/\/keep\n/)
  out = validate(source)
  assert.equal(out.ok, true)
  assert.equal(byId(out.slides[0], 'b').rect.x, b.rect.x - 24)
})

test('a quoted anchor round-trips through Rust', { skip }, () => {
  const text = 'diagram {\n shape box a1 "A"\n shape box b "B" rightOf=a1\n shape box c "C" below=a1\n}'
  const slide = validate(text).slides[0]
  const c = byId(slide, 'c')
  const source = placement.rewrite(text, slide, c, placement.POSITION_KEYS, 'below=' + JSON.stringify('b'))
  assert.match(source, /shape box c "C" below="b"\n/)
  const out = validate(source)
  assert.equal(out.ok, true)
  assert.equal(byId(out.slides[0], 'c').column, byId(out.slides[0], 'b').column)
})
