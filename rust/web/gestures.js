// Keep pointer capture on the original shape while the worker checks the move.
// Only a successful drop edits the source. Preview drawings use the original
// coordinate system so slide framing and fit-to-window never move the pointer.
function startDrag(e, node, group) {
  if (e.button !== 0 || !ready || !e.isPrimary || activeDrag) return
  e.preventDefault()
  const plane = group.parentElement
  const transform = group.getAttribute('transform') || ''
  const matrix = plane.getScreenCTM()
  const scale = Math.hypot(matrix.a, matrix.b)
  const inverse = matrix.inverse()
  const local = (ev) => new DOMPoint(ev.clientX, ev.clientY).matrixTransform(inverse)
  const start = local(e)
  const slide = report.slides[index]
  const hint = $('dragHint')
  const drag = { cancel: () => finish(false) }
  activeDrag = drag
  let moving = false,
    move,
    latest,
    preview,
    pointer,
    request,
    scheduled
  const ns = 'http://www.w3.org/2000/svg'
  function element(tag, attrs) {
    const el = document.createElementNS(ns, tag)
    for (const [k, v] of Object.entries(attrs)) el.setAttribute(k, v)
    return el
  }
  const overlay = (name) => element('g', { class: name, 'aria-hidden': true, 'pointer-events': 'none' })
  const projection = overlay('projection'),
    backgrounds = overlay('projected-containers'),
    guides = overlay('guides'),
    targets = overlay('targets')
  const relative = { rightOf: 'Right of', leftOf: 'Left of', above: 'Above', below: 'Below' }
  const containers = new Set(
    slide.nodes.filter((n) => n.kind === 'frame' || n.kind === 'lane').map((n) => n.id),
  )
  const isBackdrop = (el) => containers.has(el.dataset.node)
  const fitted = slide.nodes.some((n) => n.props.parent === node.id)
  let slots, targetRects
  function feedback(label, blocked) {
    if (hint.textContent !== label) hint.textContent = label
    paper.classList.toggle('blocked', blocked)
    hint.classList.toggle('blocked', blocked)
    hint.hidden = false
    hint.style.left = Math.max(6, Math.min(innerWidth - hint.offsetWidth - 6, pointer.clientX + 16)) + 'px'
    hint.style.top = (pointer.clientY < 60 ? pointer.clientY + 28 : pointer.clientY - 50) + 'px'
  }
  function showTargets(snap) {
    targets.replaceChildren()
    if (!snap || move.direction) return

    const x = node.rect.x + move.dx,
      y = node.rect.y + move.dy
    targetRects ??= [...new Map(slots.map(({ slot }) => [slot.col + ',' + slot.row, slot.rect])).values()]
    const nearby = targetRects
      .map((r) => [r, Math.hypot(r.x - x, r.y - y) * scale])
      .filter(([, d]) => d < 240)
      .sort((a, b) => a[1] - b[1])
      .slice(0, 4)
    for (const [r] of nearby) {
      const cx = r.x + r.w / 2,
        cy = r.y + r.h / 2,
        size = 5 / scale
      targets.append(
        element('rect', { x: r.x, y: r.y, width: r.w, height: r.h, rx: 9 }),
        element('path', {
          d: 'M' + (cx - size) + ' ' + cy + 'h' + 2 * size + 'M' + cx + ' ' + (cy - size) + 'v' + 2 * size,
        }),
      )
    }
  }
  function showCheck(result) {
    if (!result.report.ok) {
      const problem = result.report.errors[0]
      feedback(
        problem?.code === 'collision'
          ? 'Too close · Move farther away'
          : problem?.message || 'Move unavailable',
        true,
      )
      return
    }
    const svg = drawing(result.svgs[index])
    const next = result.report.slides[index].nodes.find((n) => n.id === node.id)
    const offsetX = node.rect.x + move.dx - next.rect.x
    const offsetY = node.rect.y + move.dy - next.rect.y
    const items = [...svg.querySelectorAll('[data-node],[data-edge],[data-edge-arrow],[data-edge-label]')]
    const selected = items.find((el) => el.dataset.node === node.id)
    if (!selected) return
    selected.classList.add('origin')
    const translation = 'translate(' + offsetX + ' ' + offsetY + ')'
    backgrounds.setAttribute('transform', translation)
    projection.setAttribute('transform', translation)
    backgrounds.replaceChildren(...items.filter(isBackdrop))
    projection.replaceChildren(...items.filter((el) => !isBackdrop(el)))
    plane.classList.add('projecting')
    feedback(move.label, false)
  }
  function check() {
    scheduled = 0
    if (activeDrag !== drag || !latest || request) return
    const text = latest
    const result = run({ source: text })
    preview = { text, result }
    request = result
    result
      .then((data) => {
        if (activeDrag === drag && text === latest) showCheck(data)
      })
      .catch((error) => {
        preview = null
        if (activeDrag === drag && text === latest) feedback(error.message, true)
      })
      .finally(() => {
        request = null
        if (activeDrag === drag && latest && latest !== text) check()
      })
  }
  function moveTo(ev, alt = ev.altKey) {
    pointer = ev
    if (!moving) {
      if (Math.hypot(ev.clientX - e.clientX, ev.clientY - e.clientY) < 4) return
      if (fitted) {
        finish(false)
        notify('Move the shapes inside this group to move its frame.')
        return
      }
      moving = true
      paper.classList.add('moving')
      group.classList.add('origin')
      // Keep guides above container fills and below labels on both drawings.
      const firstShape = [...plane.children].find((el) => el.hasAttribute('data-node') && !isBackdrop(el))
      plane.insertBefore(backgrounds, firstShape ?? null)
      backgrounds.after(guides, targets)
      plane.append(projection)
    }
    const pos = local(ev)
    const snap = !alt && $('snap').getAttribute('aria-pressed') === 'true'
    if (snap) slots ??= placement.slots(slide, node)
    const next = placement.propose(slide, node, pos.x - start.x, pos.y - start.y, scale, snap, slots)
    if (
      move &&
      move.dx === next.dx &&
      move.dy === next.dy &&
      next.append === move.append &&
      move.snap === snap
    )
      return
    move = next
    move.snap = snap
    move.label = move.direction
      ? relative[move.direction] + ' ' + move.anchor
      : move.append || 'Original position'
    const hasMove = !!(move.dx || move.dy || move.direction)
    plane.classList.remove('projecting')
    backgrounds.replaceChildren()
    projection.replaceChildren()
    group.setAttribute('transform', 'translate(' + move.dx + ' ' + move.dy + ') ' + transform)
    guides.replaceChildren(...move.guides.map((line) => element('line', line)))
    showTargets(snap)
    feedback(move.blocked.length ? 'Overlaps ' + move.blocked.join(', ') : move.label, !!move.blocked.length)
    try {
      latest = hasMove ? placement.rewrite(source.value, slide, node, move.remove, move.append) : null
    } catch (error) {
      finish(false)
      notify(error.message)
      return
    }
    if (!latest) return
    if (!scheduled && !request) scheduled = requestAnimationFrame(check)
  }
  function modifier(ev) {
    if (ev.key === 'Alt' && moving) {
      ev.preventDefault()
      moveTo(pointer, ev.altKey)
    }
  }
  function finish(commit) {
    if (activeDrag !== drag) return
    activeDrag = null
    group.onlostpointercapture = group.onpointermove = group.onpointercancel = group.onpointerup = null
    if (group.hasPointerCapture(e.pointerId)) group.releasePointerCapture(e.pointerId)
    window.removeEventListener('keydown', modifier)
    window.removeEventListener('keyup', modifier)
    window.removeEventListener('blur', drag.cancel)
    cancelAnimationFrame(scheduled)
    plane.classList.remove('projecting')
    paper.classList.remove('moving', 'blocked')
    group.classList.remove('origin')
    group.setAttribute('transform', transform)
    hint.hidden = true
    backgrounds.remove()
    projection.remove()
    guides.remove()
    targets.remove()
    if (!commit || !group.isConnected || !ready) return
    select(node, group, moving)
    if (latest) change(node, move.remove, move.append, preview)
  }
  group.setPointerCapture(e.pointerId)
  group.onpointermove = (ev) => {
    if (ev.pointerId === e.pointerId) moveTo(ev)
  }
  group.onpointerup = (ev) => {
    if (ev.pointerId !== e.pointerId) return
    if (moving) moveTo(ev)
    finish(true)
  }
  group.onlostpointercapture = group.onpointercancel = drag.cancel
  window.addEventListener('keydown', modifier)
  window.addEventListener('keyup', modifier)
  window.addEventListener('blur', drag.cancel)
}
