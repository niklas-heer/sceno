// Placement logic for Studio drags and the placement panel. Pure functions over
// the compact validate report and the source text; Rust decides final validity.
const placement = (() => {
  const DIRECTIONS = ['rightOf', 'leftOf', 'above', 'below', 'near']
  const SNAP_DIRECTIONS = ['rightOf', 'leftOf', 'above', 'below']
  // Every key that fixes a slot or a position. A clean relation removes them all.
  const POSITION_KEYS = [...DIRECTIONS, 'x', 'y', 'at', 'col', 'column', 'layer', 'row', 'dx', 'dy']
  const CONTAINER_KINDS = new Set(['lane', 'frame'])
  const SLOT_PX = 16 // magnet radius around a free slot, in screen pixels
  const GUIDE_PX = 6 // alignment radius for guides and the home position
  const TINY_PX = 4 // drags shorter than this are clicks
  const STEP = 4 // unsnapped offsets round to this many diagram units

  const has = (n, key) => n.props && Object.prototype.hasOwnProperty.call(n.props, key)
  const num = (v) => (Number.isFinite(Number(v)) ? Number(v) : 0)
  const fmt = (v) => String(Math.round(v * 100) / 100 || 0)
  const round = (v) => Math.round(v / STEP) * STEP || 0
  const fixed = (n) => has(n, 'x') || has(n, 'y')
  const frameIds = (slide) => new Set(slide.nodes.map((n) => n.props.parent).filter(Boolean))
  const isContainer = (n, frames) => frames.has(n.id) || CONTAINER_KINDS.has(n.kind)
  const allowsOverlap = (n) => /^(allow|true)$/i.test(String(n.props.allowOverlap ?? n.props.overlap ?? ''))
  const relation = (n) => DIRECTIONS.find((k) => has(n, k) && n.props[k])
  // The layout position before the post-layout nudge.
  const home = (n) => ({
    x: n.rect.x - num(n.props.dx),
    y: n.rect.y - num(n.props.dy),
    w: n.rect.w,
    h: n.rect.h,
  })
  const shift = (r, dx, dy) => ({ x: r.x + dx, y: r.y + dy, w: r.w, h: r.h })
  const overlaps = (a, b) =>
    a.x < b.x + b.w - 0.5 && b.x < a.x + a.w - 0.5 && a.y < b.y + b.h - 0.5 && b.y < a.y + a.h - 0.5

  // Sceno IDs are bare words. Quote anything the lexer would read as another value.
  function formatId(id) {
    const bare =
      /^[A-Za-z_][\w.-]*$/.test(id) &&
      !/^(true|false|[+-]?(inf|infinity|nan))$/i.test(id) &&
      !id.includes('->')
    return bare ? id : JSON.stringify(id)
  }

  // Shapes that follow `id` through a relative placement, transitively.
  function dependents(slide, id) {
    const children = new Map()
    for (const n of slide.nodes) {
      const dir = relation(n)
      if (!dir) continue
      const target = n.props[dir]
      if (!children.has(target)) children.set(target, [])
      children.get(target).push(n.id)
    }
    const found = new Set([id])
    for (const current of found) for (const child of children.get(current) || []) found.add(child)
    found.delete(id)
    return found
  }

  function anchors(slide, node) {
    if (!slide || !node || slide.layout === 'free') return []
    const frames = frameIds(slide)
    if (frames.has(node.id)) return []
    const forbidden = dependents(slide, node.id)
    forbidden.add(node.id)
    return slide.nodes.filter((n) => !forbidden.has(n.id) && !fixed(n) && !frames.has(n.id))
  }

  // ---- Source rewriting ----------------------------------------------------

  function readString(line, i) {
    for (let j = i + 1; j < line.length; j++) {
      if (line[j] === '\\') j++
      else if (line[j] === '"') return j + 1
    }
    return -1
  }

  // Mirrors the Rust lexer: whitespace-separated words, quoted strings,
  // key=value properties and a trailing `//` comment.
  function scan(line) {
    const items = []
    let comment = line.length,
      unsafe = false,
      i = 0
    const arrow = (j) => line[j] === '-' && line[j + 1] === '>'
    const stop = (j) => /\s/.test(line[j]) || arrow(j) || (line[j] === '/' && line[j + 1] === '/')
    while (i < line.length) {
      const c = line[i]
      if (/\s/.test(c)) {
        i++
        continue
      }
      if (c === '/' && line[i + 1] === '/') {
        comment = i
        break
      }
      if (arrow(i)) {
        unsafe = true
        i += 2
        continue
      }
      const start = i
      if (c === '"') {
        i = readString(line, i)
        if (i < 0) throw Error('This line has an unterminated quoted string.')
        items.push({ type: 'string', start, end: i })
        continue
      }
      while (i < line.length && !stop(i) && line[i] !== '=' && line[i] !== '"') i++
      const word = line.slice(start, i)
      if (/[{};]/.test(word)) unsafe = true
      if (line[i] === '=') {
        i++
        if (line[i] === '"') {
          i = readString(line, i)
          if (i < 0) throw Error('This line has an unterminated quoted string.')
        } else {
          const value = i
          while (i < line.length && !stop(i)) i++
          if (/[{};]/.test(line.slice(value, i))) unsafe = true
        }
        items.push({ type: 'prop', key: word, start, end: i })
      } else items.push({ type: 'word', text: word, start, end: i })
    }
    return { items, comment, unsafe }
  }

  function rewrite(text, slide, node, removeKeys = [], append = '') {
    const ownLine = 'Put ' + (node?.id ?? 'this shape') + ' on its own line before moving it.'
    if (!node || !Number.isInteger(node.line) || node.line < 1) throw Error('This shape has no source line.')
    const lines = text.split('\n')
    const raw = lines[node.line - 1]
    if (raw === undefined) throw Error('The source changed. Select the shape again.')
    if (
      slide &&
      (slide.nodes.filter((n) => n.line === node.line).length !== 1 ||
        (slide.edges || []).some((e) => e.line === node.line))
    )
      throw Error(ownLine)
    const cr = raw.endsWith('\r') ? '\r' : ''
    const line = cr ? raw.slice(0, -1) : raw
    const { items, comment, unsafe } = scan(line)
    if (unsafe) throw Error(ownLine)
    if (!items.some((t) => t.type === 'word' && t.text === node.id))
      throw Error('The source changed. Select ' + node.id + ' again.')
    const remove = new Set(removeKeys)
    let code = '',
      at = 0
    for (let k = 0; k < items.length; k++) {
      const t = items[k]
      if (t.type !== 'prop' || !remove.has(t.key)) continue
      // Drop the property and the whitespace that separates it from the previous token.
      let from = t.start
      const floor = k ? items[k - 1].end : 0
      while (from > floor && /\s/.test(line[from - 1])) from--
      code += line.slice(at, from)
      at = t.end
    }
    code += line.slice(at, comment)
    const tail = line.slice(comment)
    const [, body, gap] = code.match(/^([\s\S]*?)(\s*)$/)
    let next = code + tail
    if (append) next = body + ' ' + append + (tail ? gap || ' ' : gap) + tail
    if (next === line) return text
    lines[node.line - 1] = next + cr
    return lines.join('\n')
  }

  // ---- Drag proposals ------------------------------------------------------

  function span(nodes, axis) {
    if (!nodes.length) return null
    const [pos, size] = axis === 'x' ? ['x', 'w'] : ['y', 'h']
    const rects = nodes.map(home)
    return {
      start: Math.min(...rects.map((r) => r[pos])),
      end: Math.max(...rects.map((r) => r[pos] + r[size])),
      center: rects.reduce((sum, r) => sum + r[pos] + r[size] / 2, 0) / rects.length,
    }
  }

  function grid(slide, node, frames) {
    const members = slide.nodes.filter((n) => n.id !== node.id && !fixed(n) && !frames.has(n.id))
    const group = (key, axis) => {
      const by = new Map()
      for (const n of members) {
        if (!Number.isInteger(n[key])) continue
        if (!by.has(n[key])) by.set(n[key], [])
        by.get(n[key]).push(n)
      }
      return new Map([...by].map(([k, ns]) => [k, span(ns, axis)]))
    }
    const columns = group('column', 'x'),
      rows = group('row', 'y')
    // A new track opens at the layout's base spacing: columns use twice the gap, rows one gap.
    const gap = num(slide.gap) || 40
    return { members, columns, rows, hgap: gap * 2, vgap: gap }
  }

  function slotFor(g, anchor, dir, node) {
    const { w, h } = node.rect
    const col = anchor.column + (dir === 'rightOf' ? 1 : dir === 'leftOf' ? -1 : 0)
    const row = anchor.row + (dir === 'below' ? 1 : dir === 'above' ? -1 : 0)
    const ac = g.columns.get(anchor.column),
      ar = g.rows.get(anchor.row)
    let cx = g.columns.get(col)?.center,
      cy = g.rows.get(row)?.center
    if (cx === undefined)
      cx =
        dir === 'rightOf' ? ac.end + g.hgap + w / 2 : dir === 'leftOf' ? ac.start - g.hgap - w / 2 : ac.center
    if (cy === undefined)
      cy = dir === 'below' ? ar.end + g.vgap + h / 2 : dir === 'above' ? ar.start - g.vgap - h / 2 : ar.center
    const rect = { x: cx - w / 2, y: cy - h / 2, w, h }
    // Rows also attract at the anchor's top edge, where a top-aligned drop lands.
    const magnets = [rect]
    if (dir === 'rightOf' || dir === 'leftOf') magnets.push({ ...rect, y: home(anchor).y })
    return { col, row, rect, magnets }
  }

  // Nodes the moving shapes must not cover.
  function obstacles(slide, node, moving, frames) {
    if (allowsOverlap(node)) return []
    return slide.nodes.filter(
      (n) => n.id !== node.id && !moving.has(n.id) && !isContainer(n, frames) && !allowsOverlap(n),
    )
  }

  // Shapes in `moving` are laid out again by Rust, so they neither block nor get checked.
  function collisions(slide, node, moving, frames, dx, dy) {
    const r = shift(node.rect, dx, dy)
    return obstacles(slide, node, moving, frames)
      .filter((o) => overlaps(r, o.rect))
      .map((o) => o.id)
  }

  // Edge and center alignment against nearby shapes. Returns a correction per axis.
  function align(slide, node, rect, threshold) {
    // Fitted containers cannot move, so a draggable node has no children.
    const others = slide.nodes.filter((n) => n.id !== node.id)
    const lines = (r, axis) =>
      axis === 'x' ? [r.x, r.x + r.w / 2, r.x + r.w] : [r.y, r.y + r.h / 2, r.y + r.h]
    const best = { x: null, y: null }
    for (const axis of ['x', 'y']) {
      let min = threshold + 1e-9
      for (const o of others)
        for (const v of lines(o.rect, axis))
          for (const m of lines(rect, axis)) {
            const d = v - m
            if (Math.abs(d) < min) {
              min = Math.abs(d)
              best[axis] = d
            }
          }
    }
    return { best, others, lines }
  }

  function guidesFor(rect, others, lines, axes) {
    const guides = []
    for (const axis of axes) {
      const values = lines(rect, axis)
      for (const v of new Set(values)) {
        const aligned = others.filter((o) => lines(o.rect, axis).some((ov) => Math.abs(ov - v) < 0.01))
        if (!aligned.length) continue
        const all = [rect, ...aligned.map((o) => o.rect)]
        if (axis === 'x') {
          const y1 = Math.min(...all.map((r) => r.y)),
            y2 = Math.max(...all.map((r) => r.y + r.h))
          guides.push({ x1: v, y1, x2: v, y2 })
        } else {
          const x1 = Math.min(...all.map((r) => r.x)),
            x2 = Math.max(...all.map((r) => r.x + r.w))
          guides.push({ x1, y1: v, x2, y2: v })
        }
      }
    }
    return guides
  }

  function slots(slide, node) {
    if (slide.layout === 'free' || fixed(node)) return []
    const frames = frameIds(slide),
      followers = dependents(slide, node.id)
    const g = grid(slide, node, frames)
    const parent = node.props.parent || ''
    const occupied = new Set(g.members.map((n) => n.column + ',' + n.row))
    const own = node.column + ',' + node.row
    const others = obstacles(slide, node, followers, frames)
    const choices = []
    for (const a of anchors(slide, node)) {
      if ((a.props.parent || '') !== parent || !Number.isInteger(a.column) || !Number.isInteger(a.row))
        continue
      for (const dir of SNAP_DIRECTIONS) {
        const slot = slotFor(g, a, dir, node)
        const key = slot.col + ',' + slot.row
        if (key === own || occupied.has(key)) continue
        if (others.some((o) => overlaps(slot.rect, o.rect))) continue
        choices.push({ slot, a, dir })
      }
    }
    return choices
  }

  function propose(slide, node, dx, dy, scale, snap = true, options) {
    dx = num(dx)
    dy = num(dy)
    const s = Number(scale) > 0 ? Number(scale) : 1
    const none = {
      dx: 0,
      dy: 0,
      remove: [],
      append: '',
      anchor: null,
      direction: null,
      guides: [],
      blocked: [],
    }
    if (!slide || !node?.rect || Math.hypot(dx, dy) * s < TINY_PX) return none
    const frames = frameIds(slide)
    // Fitted frames follow their children; the caller explains how to move them.
    if (frames.has(node.id)) return none
    const absolute = slide.layout === 'free' || fixed(node)
    const followers = dependents(slide, node.id)
    const result = (fx, fy, extra, moving = new Set()) => ({
      dx: Number(fmt(fx)),
      dy: Number(fmt(fy)),
      anchor: null,
      direction: null,
      guides: [],
      ...extra,
      blocked: collisions(slide, node, moving, frames, fx, fy),
    })

    if (!absolute && snap) {
      const target = shift(node.rect, dx, dy)
      let best = null
      for (const { slot, a, dir } of options ?? slots(slide, node)) {
        const dist = Math.min(...slot.magnets.map((m) => Math.hypot(target.x - m.x, target.y - m.y)))
        if (dist * s <= SLOT_PX && (!best || dist < best.dist)) best = { dist, slot, a, dir }
      }
      if (best) {
        const { slot, a, dir } = best
        const fx = slot.rect.x - node.rect.x,
          fy = slot.rect.y - node.rect.y
        const ar = a.rect
        const from = { x: ar.x + ar.w / 2, y: ar.y + ar.h / 2 }
        const to = { x: slot.rect.x + slot.rect.w / 2, y: slot.rect.y + slot.rect.h / 2 }
        // Followers keep their relation; Rust lays them out again around the new slot.
        return result(
          fx,
          fy,
          {
            remove: POSITION_KEYS.slice(),
            append: dir + '=' + formatId(a.id),
            anchor: a.id,
            direction: dir,
            guides: [{ x1: from.x, y1: from.y, x2: to.x, y2: to.y }],
          },
          followers,
        )
      }
    }

    // Free movement: absolute coordinates for fixed shapes, a nudge for grid shapes.
    const base = absolute ? { x: 0, y: 0 } : { x: num(node.props.dx), y: num(node.props.dy) }
    let fx = round(dx),
      fy = round(dy),
      guides = []
    if (snap) {
      const threshold = GUIDE_PX / s
      const homeX = !absolute && Math.abs(base.x + dx) <= threshold
      const homeY = !absolute && Math.abs(base.y + dy) <= threshold
      const raw = shift(node.rect, homeX ? -base.x : dx, homeY ? -base.y : dy)
      const { best, others, lines } = align(slide, node, raw, threshold)
      if (homeX) fx = -base.x
      else if (best.x !== null) fx = dx + best.x
      if (homeY) fy = -base.y
      else if (best.y !== null) fy = dy + best.y
      const axes = []
      if (homeX || best.x !== null) axes.push('x')
      if (homeY || best.y !== null) axes.push('y')
      guides = guidesFor(shift(node.rect, fx, fy), others, lines, axes)
    }
    fx = Number(fmt(fx))
    fy = Number(fmt(fy))
    if (!fx && !fy) return none
    let remove, append
    if (absolute) {
      const x = has(node, 'x') ? num(node.props.x) : home(node).x
      const y = has(node, 'y') ? num(node.props.y) : home(node).y
      remove = ['x', 'y']
      append = 'x=' + fmt(x + fx) + ' y=' + fmt(y + fy)
    } else {
      const tx = Number(fmt(base.x + fx)),
        ty = Number(fmt(base.y + fy))
      remove = ['dx', 'dy']
      append = [tx && 'dx=' + fmt(tx), ty && 'dy=' + fmt(ty)].filter(Boolean).join(' ')
    }
    // Followers keep their slots while a shape is nudged or fixed, so they can block it.
    return result(fx, fy, { remove, append, guides })
  }

  return { slots, anchors, propose, rewrite, formatId, POSITION_KEYS }
})()
if (typeof module !== 'undefined' && module.exports) module.exports = placement
