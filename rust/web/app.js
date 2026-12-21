'use strict'
const $ = (id) => document.getElementById(id)
const icons = {
  play: 'M6 4v16l13-8Z',
  folder: 'M3 19V5h7l2 3h9v3M3 19l3-8h16l-3 8Z',
  layers: 'M2 7l10-5 10 5-10 5Z M2 12l10 5 10-5 M2 17l10 5 10-5',
  down: 'M6 9l6 6 6-6',
  left: 'M15 6l-6 6 6 6',
  right: 'M9 6l6 6-6 6',
  download: 'M12 3v12m-5-5 5 5 5-5M4 15v5h16v-5',
  code: 'M7 6l-5 6 5 6 M17 6l5 6-5 6 M14 4l-4 16',
  undo: 'M3 11h11a5 5 0 0 1 0 10h-3M8 6l-5 5 5 5',
  redo: 'M21 11H10a5 5 0 0 0 0 10h3M16 6l5 5-5 5',
  blocks: 'M3 3h7v7H3z M14 14h7v7h-7z M3 14h7v7H3z M14 6h7 M17.5 2.5v7',
  frame: 'M5 4h14q2 0 2 2v12q0 2-2 2H5q-2 0-2-2V6q0-2 2-2Z M3 9h18',
  maximize: 'M3 9V3h6 M15 3h6v6 M21 15v6h-6 M9 21H3v-6',
  fit: 'M3 7V3h4m10 0h4v4m0 10v4h-4M7 21H3v-4M7 8h10v8H7Z',
  plus: 'M5 12h14M12 5v14',
  minus: 'M5 12h14',
  close: 'M6 6l12 12M18 6 6 18',
}
for (const i of document.querySelectorAll('i[data-icon]')) {
  i.innerHTML = '<svg viewBox="0 0 24 24" aria-hidden="true"><path d="' + icons[i.dataset.icon] + '"/></svg>'
}

const source = $('source'),
  paper = $('paper'),
  canvas = $('canvas'),
  main = document.querySelector('main')
const undo = [],
  redo = []
let report,
  svgs = [],
  index = 0,
  zoom = 0,
  selection = null,
  ready = false
let revision = 0,
  debounce,
  noticeTimer,
  worker,
  job = 0
const workerURL = URL.createObjectURL(new Blob([resources.worker], { type: 'text/javascript' }))
const pending = new Map()
function restart(error) {
  worker?.terminate()
  worker = null
  for (const p of pending.values()) {
    clearTimeout(p.timer)
    p.reject(Error(error))
  }
  pending.clear()
}
function run(payload) {
  if (!worker) {
    worker = new Worker(workerURL)
    worker.onerror = () => restart('The local engine stopped. Edit the source to retry.')
    worker.onmessage = ({ data }) => {
      const task = pending.get(data.id)
      if (!task) return
      clearTimeout(task.timer)
      pending.delete(data.id)
      if (data.error) task.reject(Error(data.error))
      else task.resolve(data)
    }
  }
  return new Promise((resolve, reject) => {
    const id = ++job
    const timer = setTimeout(() => restart('Processing took too long. Try a smaller diagram.'), 8000)
    pending.set(id, { resolve, reject, timer })
    worker.postMessage({ ...payload, id })
  })
}
function notify(text) {
  $('notice').textContent = text
  $('notice').hidden = false
  clearTimeout(noticeTimer)
  noticeTimer = setTimeout(() => ($('notice').hidden = true), 3600)
}
function highlight() {
  const fragment = document.createDocumentFragment()
  for (const line of source.value.split('\n')) {
    const div = document.createElement('div')
    let end = 0
    for (const match of line.matchAll(
      /"(?:[^"\\]|\\.)*"|\/\/.*|[\w.-]+(?=\s*=)|\b(?:shape|diagram|slide|edge|code|theme)\b/g,
    )) {
      const token = match[0],
        span = document.createElement('span')
      span.className = token.startsWith('"')
        ? 'string'
        : token.startsWith('//')
          ? 'comment'
          : /^\s*=/.test(line.slice(match.index + token.length))
            ? 'key'
            : 'keyword'
      span.textContent = token
      div.append(line.slice(end, match.index), span)
      end = match.index + token.length
    }
    div.append(line.slice(end) || (!line ? '\u200b' : ''))
    fragment.append(div)
  }
  $('code').replaceChildren(fragment)
  syncScroll()
  cursor()
}
function syncScroll() {
  $('code').scrollTop = source.scrollTop
}
function cursor() {
  const prefix = source.value.slice(0, source.selectionStart)
  $('cursor').textContent =
    'Ln ' + prefix.split('\n').length + '   Col ' + (prefix.length - prefix.lastIndexOf('\n'))
}
source.onscroll = syncScroll
source.onselectionchange = cursor
function jump(line, focus = true) {
  if (!line) return
  const el = $('code').children[line - 1]
  if (!el) return
  $('code').querySelector('.active')?.classList.remove('active')
  el.classList.add('active')
  if (focus) {
    main.classList.remove('full')
    const start = source.value.split('\n', line - 1).reduce((n, s) => n + s.length + 1, 0)
    source.focus()
    source.setSelectionRange(start, start)
  }
  source.scrollTop = el.offsetTop - source.clientHeight / 3
  syncScroll()
}
function setReady(value) {
  ready = value
  paper.inert = !value
  for (const b of document.querySelectorAll('[data-format]:not([data-format=kdl]),#nav button,#present,#cardStyle'))
    b.disabled = !value
  if (!value) deselect()
}
function findings(errors, warnings) {
  const list = $('issues'),
    status = $('status')
  const problems = [...errors, ...warnings]
  list.replaceChildren()
  status.disabled = !problems.length
  status.className = errors.length ? 'error' : warnings.length ? 'warn' : ''
  status.textContent = errors.length
    ? errors.length + ' error' + (errors.length === 1 ? '' : 's')
    : warnings.length
      ? warnings.length + ' warning' + (warnings.length === 1 ? '' : 's')
      : 'No issues found'
  for (const problem of problems) {
    const row = document.createElement('button')
    row.textContent =
      (problem.slide_index ? 'Slide ' + problem.slide_index + ' · ' : '') +
      (problem.line ? 'Line ' + problem.line + ' · ' : '') +
      problem.message
    const fix = document.createElement('small')
    fix.textContent = problem.fix || ''
    row.append(fix)
    row.onclick = () => {
      if (ready && problem.slide_index) showSlide(problem.slide_index - 1)
      jump(problem.line)
    }
    list.append(row)
    for (const candidate of problem.repairs || []) {
      if (problem.code !== 'collision' || 'overlap' in candidate.properties) continue
      const review = document.createElement('button')
      review.className = 'review'
      review.textContent =
        'Review · ' +
        candidate.target +
        ' ' +
        Object.entries(candidate.properties)
          .map(([k, v]) => k + '=' + v)
          .join(' ')
      review.onclick = () => reviewRepair(problem, candidate)
      list.append(review)
    }
  }
  list.hidden = !errors.length
  status.setAttribute('aria-expanded', String(!list.hidden))
}
$('status').onclick = () => {
  $('issues').hidden = !$('issues').hidden
  $('status').setAttribute('aria-expanded', String(!$('issues').hidden))
}
async function reviewRepair(issue, candidate) {
  const id = revision
  const original = source.value
  try {
    const { repaired } = await run({
      source: original,
      repair: { slide_index: issue.slide_index, nodes: issue.nodes, candidate },
    })
    if (id !== revision || original !== source.value || $('repair').open) return
    const oldLines = original.split('\n'),
      newLines = repaired.split(/\r?\n/)
    const line = oldLines.findIndex((s, i) => s !== newLines[i])
    if (line === -1) throw Error('The repair no longer applies.')
    $('reason').textContent = candidate.reason
    $('before').textContent = oldLines[line]
    $('after').textContent = newLines[line]
    $('check').textContent =
      'The engine checked this change against the current diagram. Undo restores the previous line.'
    $('accept').onclick = () => {
      $('repair').close()
      if (id !== revision || original !== source.value)
        return notify('The source has changed. Review the repair again.')
      remember()
      source.value = repaired
      update(true)
      jump(line + 1)
    }
    $('repair').showModal()
  } catch (e) {
    if (id === revision) notify(e.message)
  }
}
function update(now = false, keepID, checked) {
  const id = ++revision
  clearTimeout(noticeTimer)
  $('notice').hidden = true
  clearTimeout(debounce)
  setReady(false)
  highlight()
  $('undo').disabled = !undo.length
  $('redo').disabled = !redo.length
  $('issues').hidden = true
  $('status').setAttribute('aria-expanded', 'false')
  $('status').disabled = true
  $('status').textContent = 'Checking…'
  $('status').className = ''
  $('stale').hidden = !paper.firstChild
  debounce = setTimeout(
    async () => {
      try {
        const result = checked ?? (await run({ source: source.value }))
        if (id !== revision) return
        const { errors, warnings, ok } = result.report
        if (ok) {
          report = result.report
          svgs = result.svgs
          setReady(true)
          showSlide(Math.min(index, svgs.length - 1), keepID)
        } else if (!errors.length) errors.push({ message: 'Add a diagram and at least one shape.' })
        findings(errors, warnings)
      } catch (error) {
        if (id !== revision) return
        setReady(false)
        findings([{ message: error.message }], [])
      }
      $('stale').hidden = ready || !paper.firstChild
      $('empty').hidden = !!paper.firstChild
      $('empty').textContent = 'Fix the source to see a preview.'
    },
    now ? 0 : 120,
  )
}
const snapshot = () => ({
  source: source.value,
  name: $('filename').textContent,
  pos: source.selectionStart,
  index,
})
let typing
function remember() {
  typing = null
  undo.push(snapshot())
  if (undo.length > 80) undo.shift()
  redo.length = 0
}
function restore(state) {
  typing = null
  source.value = state.source
  source.setSelectionRange(state.pos, state.pos)
  $('filename').textContent = state.name
  document.title = state.name + ' · Sceno Studio'
  index = state.index
  update(true)
}
function replace(text, name) {
  remember()
  zoom = 0
  restore({ source: text, name, index: 0, pos: 0 })
  source.scrollTop = 0
}
function historyStep(from, to) {
  if (!from.length) return
  to.push(snapshot())
  restore(from.pop())
}
$('undo').onclick = () => historyStep(undo, redo)
$('redo').onclick = () => historyStep(redo, undo)
source.onbeforeinput = (e) => {
  if (e.inputType === 'historyUndo' || e.inputType === 'historyRedo') {
    e.preventDefault()
    $(e.inputType === 'historyUndo' ? 'undo' : 'redo').click()
  } else if (
    !typing ||
    typing.type !== e.inputType ||
    performance.now() - typing.time > 650 ||
    source.selectionStart !== typing.pos ||
    source.selectionEnd !== typing.pos
  )
    remember()
}
source.oninput = (e) => {
  typing = ['insertText', 'deleteContentBackward', 'deleteContentForward'].includes(e.inputType)
    ? { type: e.inputType, time: performance.now(), pos: source.selectionEnd }
    : null
  update()
}
source.onblur = () => {
  typing = null
}
document.addEventListener('keydown', (e) => {
  if ($('generator').open || $('repair').open || $('player').open) return
  if (e.key === 'Escape') {
    deselect()
    main.classList.remove('full')
  }
  if (!e.metaKey && !e.ctrlKey) return
  const key = e.key.toLowerCase()
  if (['z', 'y', 's', 'o'].includes(key)) {
    e.preventDefault()
    if (key === 's') download('kdl')
    else if (key === 'o') $('open').click()
    else $(key === 'y' || e.shiftKey ? 'redo' : 'undo').click()
  }
})
// Import the renderer's drawing primitives only. Never insert source markup as HTML.
function drawing(text) {
  const doc = new DOMParser().parseFromString(text, 'image/svg+xml')
  const root = doc.documentElement
  const allowed = new Set(
    'svg defs marker path rect circle ellipse line polyline polygon g text tspan title desc clipPath filter feDropShadow feGaussianBlur feOffset feMerge feMergeNode linearGradient stop'.split(
      ' ',
    ),
  )
  if (root.localName !== 'svg') throw Error('The renderer produced an unreadable SVG.')
  for (const el of doc.querySelectorAll('*')) {
    if (el.namespaceURI !== 'http://www.w3.org/2000/svg' || !allowed.has(el.localName))
      throw Error('Unexpected SVG element ' + el.localName)
    for (const a of el.attributes) {
      if (
        /^on|^href$|^style$/i.test(a.localName) ||
        (/url\s*\(/i.test(a.value) && !/^url\(#[\w-]+\)$/.test(a.value) && a.name !== 'data-node')
      )
        throw Error('Unexpected SVG attribute ' + a.name)
    }
  }
  return document.importNode(root, true)
}
function showSlide(n, keepID) {
  if (!ready || !svgs[n]) return
  deselect()
  const svg = drawing(svgs[n])
  index = n
  paper.replaceChildren(svg)
  const d = report.slides[n]
  $('cardStyle').value = d.props.style
  $('cardStyle').querySelector('[value=sketch]').hidden = d.props.style !== 'sketch'
  $('counts').textContent =
    d.nodes.length + ' shapes · ' + d.edges.length + ' connectors · Score ' + report.slide_scores[n] + '/100'
  $('nav').hidden = svgs.length < 2
  $('present').hidden = svgs.length < 2
  $('index').textContent = n + 1 + ' / ' + svgs.length
  $('prev').disabled = n === 0
  $('next').disabled = n + 1 === svgs.length
  const byID = new Map(d.nodes.map((n) => [n.id, n]))
  for (const group of svg.querySelectorAll('[data-node]')) {
    const node = byID.get(group.dataset.node)
    if (!node) continue
    if (node.id === keepID) select(node, group, true)
    group.setAttribute('tabindex', '0')
    group.setAttribute('role', 'button')
    group.setAttribute('aria-label', 'Place ' + (node.label || node.id))
    group.onkeydown = (e) => {
      if (['Enter', ' '].includes(e.key)) {
        e.preventDefault()
        select(node, group)
        if (!$('placement').hidden) $('direction').focus()
      }
    }
    group.onpointerdown = (e) => startDrag(e, node, group)
  }
  resize()
}
function resize() {
  const svg = paper.firstChild
  if (!svg) return
  const { width: w, height: h } = svg.viewBox.baseVal
  const padding = parseFloat(getComputedStyle(canvas).padding) * 2
  const fit = Math.min(1.6, (canvas.clientWidth - padding) / w, (canvas.clientHeight - padding) / h)
  const factor = Math.min(100000 / Math.max(w, h), zoom || fit)
  paper.style.width = Math.max(1, w * factor) + 'px'
  paper.style.height = Math.max(1, h * factor) + 'px'
  $('zoom').textContent = factor < 0.005 ? '<1%' : Math.round(factor * 100) + '%'
}
new ResizeObserver(resize).observe(canvas)
function scale(by) {
  const svg = paper.firstChild
  if (!svg) return
  const ratio = paper.getBoundingClientRect().width / svg.viewBox.baseVal.width
  zoom = Math.min(
    5,
    Math.max(
      0.01,
      Math.min(100000 / Math.max(svg.viewBox.baseVal.width, svg.viewBox.baseVal.height), ratio * by),
    ),
  )
  resize()
}
$('plus').onclick = () => scale(1.25)
$('minus').onclick = () => scale(0.8)
$('zoom').onclick = () => {
  zoom = 1
  resize()
}
$('fit').onclick = () => {
  zoom = 0
  resize()
}
$('focus').onclick = () => main.classList.toggle('full')
$('prev').onclick = () => showSlide(index - 1)
$('next').onclick = () => showSlide(index + 1)
canvas.onpointerdown = (e) => {
  if (!e.target.closest('[data-node]')) deselect()
}
const defaultHint = $('hint').textContent
const directions = ['rightOf', 'leftOf', 'above', 'below', 'near']
function deselect() {
  selection = null
  $('hint').textContent = defaultHint
  $('placement').hidden = true
  paper.querySelector('.selected')?.classList.remove('selected')
  $('code').querySelector('.active')?.classList.remove('active')
}
function select(node, group, quiet = false) {
  deselect()
  if (!ready) return
  selection = node
  const r = node.rect
  $('hint').textContent =
    node.id +
    ' · ' +
    Math.round(r.w) +
    ' × ' +
    Math.round(r.h) +
    ' px · x ' +
    Math.round(r.x) +
    ' · y ' +
    Math.round(r.y)
  group.classList.add('selected')
  jump(node.line, false)
  const d = report.slides[index]
  const frames = new Set(d.nodes.map((n) => n.props.parent).filter(Boolean))
  const grid = (n) => !('x' in n.props || 'y' in n.props) && !frames.has(n.id)
  if (d.layout === 'free' || frames.has(node.id)) return
  // Exclude the selected shape and every dependent in one traversal.
  const children = new Map()
  for (const n of d.nodes) {
    const dir = directions.find((k) => n.props[k])
    if (!dir) continue
    const parent = n.props[dir]
    if (!children.has(parent)) children.set(parent, [])
    children.get(parent).push(n.id)
  }
  const forbidden = new Set([node.id])
  for (const id of forbidden) for (const child of children.get(id) || []) forbidden.add(child)
  const candidates = d.nodes.filter((n) => !forbidden.has(n.id) && grid(n))
  if (!candidates.length) {
    if (!quiet) notify('No independent anchor for ' + node.id + '. Drag the shape to move it.')
    return
  }
  $('selected').textContent = node.id
  $('anchor').replaceChildren(...candidates.map((n) => new Option(n.id, n.id)))
  const key = directions.find((k) => node.props[k])
  $('direction').value = key || 'rightOf'
  if (key) $('anchor').value = node.props[key]
  $('placement').hidden = false
}
// Only rewrite one unambiguous node statement. Keep quoted text and comments intact.
// Edit only a diagram header. Quoted labels and comments can contain
// "style=" too, so treat them as indivisible tokens.
function withStyle(text, next) {
  const header = /^([ \t]*diagram\b)([^\n]*)/m
  const statement = /^([ \t]*style(?:[ \t]*=[ \t]*|[ \t]+))(?:"(?:illustrated|polished|sketch)"|(?:illustrated|polished|sketch)\b)/gm
  if (statement.test(text)) return text.replace(statement, (_, prefix) => prefix + next)
  if (!header.test(text)) return 'style ' + next + '\n' + text
  return text.replace(header, (line, keyword, rest) => {
    let found = false
    const updated = rest.replace(
      /"(?:[^"\\]|\\.)*"|\/\/.*|[{};].*|(\s+style\s*=\s*)(?:"(?:[^"\\]|\\.)*"|[\w-]+)/g,
      (part, prefix) => {
        if (!prefix) return part
        found = true
        return prefix + next
      },
    )
    return keyword + (found ? updated : ' style=' + next + rest)
  })
}
$('cardStyle').onchange = async (e) => {
  const next = e.target.value
  const previous = report.slides[index].props.style
  const proposed = withStyle(source.value, next)
  const version = revision
  e.target.disabled = true
  try {
    const checked = await run({ source: proposed })
    if (version !== revision) return
    if (!checked.report.ok) {
      notify('Style unchanged. ' + (checked.report.errors[0]?.message || 'Check the diagram layout.'))
      return
    }
    if (checked.report.slides.some((slide) => slide.props.style !== next)) {
      notify('Set style=' + next + ' in the source. Check for another style setting.')
      return
    }
    remember()
    source.value = proposed
    update(true, undefined, checked)
  } catch (error) {
    if (version === revision) notify(error.message)
  } finally {
    if (version === revision) {
      e.target.value = previous
      e.target.disabled = !ready
    }
  }
}
async function change(node, remove, append) {
  if (!ready || !node || selection !== node || paper.inert) return
  const lines = source.value.split('\n'),
    line = lines[node.line - 1]
  if (!line) return
  const tokens =
    /"(?:[^"\\]|\\.)*"|\/\/.*|[{};]|\s+([A-Za-z][\w-]*)\s*=\s*(?:"(?:[^"\\]|\\.)*"|(?:(?!\/\/)[^\s;{}])+)/g
  let comment = '',
    unsafe = false
  const code = line.replace(tokens, (part, key) => {
    if (part.startsWith('//')) {
      comment = ' ' + part
      return ''
    }
    if (/^[{};]$/.test(part)) unsafe = true
    return key && remove.includes(key) ? '' : part
  })
  const slide = report.slides[index]
  if (
    unsafe ||
    slide.edges.some((e) => e.line === node.line) ||
    slide.nodes.filter((n) => n.line === node.line).length !== 1
  ) {
    notify('Put this shape on its own line before moving it.')
    return
  }
  lines[node.line - 1] = code.trimEnd() + ' ' + append + comment
  const proposed = lines.join('\n')
  if (proposed === source.value) return
  // Check a canvas gesture before changing the source or adding an undo step.
  const version = revision
  paper.inert = true
  $('apply').disabled = true
  try {
    const checked = await run({ source: proposed })
    if (version !== revision || selection !== node || slide !== report.slides[index]) return
    if (!checked.report.ok) {
      const problem = checked.report.errors[0]
      notify(
        problem?.code === 'collision'
          ? 'Move cancelled. Leave more space between the shapes.'
          : 'Move cancelled. ' + (problem?.message || 'Try another position.'),
      )
      return
    }
    remember()
    source.value = proposed
    update(true, node.id, checked)
  } catch (error) {
    if (version === revision) notify(error.message)
  } finally {
    if (version === revision) paper.inert = !ready
    $('apply').disabled = false
  }
}
$('apply').onclick = () => {
  const id = $('anchor').value
  change(
    selection,
    [...directions, 'x', 'y', 'at', 'col', 'column', 'layer', 'row', 'dx', 'dy'],
    $('direction').value + '=' + (/^[a-zA-Z_][\w.-]*$/.test(id) ? id : JSON.stringify(id)),
  )
}
$('close').onclick = deselect
function startDrag(e, node, group) {
  if (e.button !== 0 || !ready || !e.isPrimary) return
  e.preventDefault()
  const matrix = group.parentElement.getScreenCTM().inverse()
  const local = (ev) => new DOMPoint(ev.clientX, ev.clientY).matrixTransform(matrix)
  const start = local(e)
  const transform = group.getAttribute('transform') || ''
  group.setPointerCapture(e.pointerId)
  let dx = 0,
    dy = 0
  group.onpointermove = (ev) => {
    if (!dx && !dy && Math.hypot(ev.clientX - e.clientX, ev.clientY - e.clientY) < 4) return
    const point = local(ev)
    dx = Math.round((point.x - start.x) / 4) * 4
    dy = Math.round((point.y - start.y) / 4) * 4
    group.setAttribute('transform', 'translate(' + dx + ' ' + dy + ') ' + transform)
  }
  group.onlostpointercapture =
    group.onpointercancel =
    group.onpointerup =
      (ev) => {
        group.onlostpointercapture = group.onpointermove = group.onpointercancel = group.onpointerup = null
        group.setAttribute('transform', transform)
        if (ev.type !== 'pointerup' || !group.isConnected || !ready) return
        select(node, group, !!(dx || dy))
        if (!dx && !dy) return
        if (report.slides[index].nodes.some((n) => n.props.parent === node.id)) {
          notify('Move the shapes inside this group to move its frame.')
          return
        }
        const keys = 'x' in node.props ? ['x', 'y'] : ['dx', 'dy']
        change(
          node,
          keys,
          keys.map((k, i) => k + '=' + (Number(node.props[k] || 0) + (i ? dy : dx))).join(' '),
        )
      }
}
$('open').onclick = () => $('file').click()
$('file').onchange = async () => {
  const file = $('file').files[0]
  $('file').value = ''
  if (!file) return
  if (file.size > 1024 * 1024) return notify('Open a KDL file smaller than 1 MiB.')
  try {
    replace(await file.text(), file.name)
  } catch (e) {
    notify(e.message)
  }
}
for (const [name, text] of Object.entries(resources.templates)) {
  const button = document.createElement('button')
  button.textContent = name
  if (name === 'worker-outage.kdl' || name === 'illustrated.kdl') {
    const tag = document.createElement('small')
    tag.textContent = name === 'illustrated.kdl' ? 'Vector art' : 'Walkthrough'
    button.append(tag)
  }
  button.onclick = () => {
    $('library').hidePopover()
    replace(text, name)
  }
  $('library').append(button)
}
for (const [id, target] of [
  ['examples', 'library'],
  ['export', 'downloads'],
]) {
  const menu = $(target)
  menu.addEventListener('beforetoggle', () => {
    const rect = $(id).getBoundingClientRect()
    menu.style.top = rect.bottom + 6 + 'px'
    menu.style.left = Math.max(6, rect.right - 232) + 'px'
  })
}
let component
function loadComponent() {
  if (component) {
    component.input = $('data').value
    component.script = $('script').value
  }
  const key = $('component').value
  component = resources.components[key]
  $('data').value = component.input
  $('script').value = component.script
  $('description').textContent =
    key === 'worker-outage'
      ? 'Change the workload or the outage duration. Generate four editable slides, then choose Walkthrough to play them.'
      : 'Edit the stages below. Change wrap to set the number of stages per row. Generate replaces your diagram with editable KDL.'
  $('failure').textContent = ''
}
$('component').onchange = loadComponent
loadComponent()
$('morrow').onclick = () => {
  const example = $('filename').textContent.replace(/\.kdl$/i, '')
  if (Object.hasOwn(resources.components, example) && $('component').value !== example) {
    $('component').value = example
    loadComponent()
  }
  $('failure').textContent = ''
  $('generator').showModal()
}
let expansion = 0
$('generator').onclose = () => {
  expansion++
  $('generate').disabled = false
  $('component').disabled = false
}
$('generate').onclick = async () => {
  const id = ++expansion
  $('generate').disabled = true
  $('component').disabled = true
  $('failure').textContent = ''
  try {
    const { generated } = await run({ script: $('script').value, input: $('data').value })
    if (id !== expansion || !$('generator').open) return
    $('generator').close()
    replace(generated, $('component').value === 'worker-outage' ? 'worker-outage.kdl' : 'generated.kdl')
  } catch (e) {
    if (id === expansion) $('failure').textContent = e.message
  } finally {
    if (id === expansion) $('generate').disabled = $('component').disabled = false
  }
}
function fontStyles() {
  const fonts = [...document.styleSheets[0].cssRules]
    .filter((r) => r.type === CSSRule.FONT_FACE_RULE && r.style.fontFamily === 'Inter')
    .map((r) => r.cssText)
    .join('')
  return '/*' + resources.interLicense + '*/' + fonts
}
function standalone(svg) {
  return svg.replace('>', () => '><style>' + fontStyles() + '</style>')
}
async function png(svg) {
  const { width, height } = paper.firstChild.viewBox.baseVal
  const w = Math.floor(width * 2),
    h = Math.floor(height * 2)
  if (w > 32768 || h > 32768 || w * h > 32000000)
    throw Error('This PNG would be too large. Export SVG instead.')
  const img = new Image()
  const url = URL.createObjectURL(new Blob([svg], { type: 'image/svg+xml' }))
  try {
    img.src = url
    await img.decode()
    const c = document.createElement('canvas')
    c.width = w
    c.height = h
    c.getContext('2d').drawImage(img, 0, 0, w, h)
    const blob = await new Promise((resolve) => c.toBlob(resolve, 'image/png'))
    if (!blob) throw Error('PNG encoding failed.')
    return blob
  } finally {
    URL.revokeObjectURL(url)
  }
}
// Native export and Studio share the exact same player. Only the rendered
// drawing and plain step copy go into the file, never source or component code.
function walkthrough() {
  const steps = svgs.map((text, i) => {
    const slide = report.slides[i]
    const template = document.createElement('template')
    if (slide.theme === 'dark') template.dataset.theme = 'dark'
    if (i === 0 && slide.props.deckTitle) template.dataset.deck = slide.props.deckTitle
    template.dataset.title = slide.title
    template.dataset.caption = slide.props.caption || ''
    if (slide.props.meter) {
      for (const key of ['meter', 'start', 'end', 'durationMs']) {
        if (slide.props[key] !== undefined) template.dataset[key] = slide.props[key]
      }
    }
    template.content.append(drawing(text))
    return template.outerHTML
  })
  return resources.walkthrough.replace('/*FONTS*/', fontStyles).replace('<!--STEPS-->', () => steps.join(''))
}
const player = $('player')
const frame = player.querySelector('iframe')
$('present').onclick = () => {
  if (!ready) return
  try {
    frame.srcdoc = walkthrough()
    player.showModal()
  } catch (e) {
    notify(e.message)
  }
}
window.addEventListener('message', (e) => {
  if (player.open && e.source === frame.contentWindow && e.data === 'sceno:close-walkthrough') player.close()
})
frame.onload = () => {
  if (player.open) frame.contentWindow.focus()
}
player.onclose = () => {
  frame.srcdoc = ''
}
async function download(format) {
  if (format !== 'kdl' && !ready) return
  $('downloads').hidePopover()
  let file = $('filename').textContent.replace(/\.kdl$/i, '')
  if (['svg', 'png'].includes(format) && svgs.length > 1) file += '-' + (index + 1)
  try {
    let blob
    if (format === 'kdl') blob = new Blob([source.value], { type: 'text/plain' })
    if (format === 'svg') blob = new Blob([standalone(svgs[index])], { type: 'image/svg+xml' })
    if (format === 'png') blob = await png(standalone(svgs[index]))
    if (format === 'walkthrough') {
      blob = new Blob([walkthrough()], { type: 'text/html' })
      format = 'walkthrough.html'
    }
    if (format === 'html') {
      const slides = svgs.map((svg, i) => {
        const root = drawing(svg)
        root.querySelector('#shadow')?.setAttribute('id', 'shadow-' + i)
        for (const node of root.querySelectorAll('[filter="url(#shadow)"]'))
          node.setAttribute('filter', 'url(#shadow-' + i + ')')
        return '<section><div class="slide-inner">' + root.outerHTML + '</div></section>'
      })
      const title = document.createElement('title')
      const first = report.slides[0]
      title.textContent = first.props.deckTitle || first.props.title || first.title || file || 'Sceno'
      const theme = document.createElement('div')
      const canvas = drawing(svgs[0]).querySelector(':scope > rect')
      const fill = canvas?.getAttribute('fill')
      theme.style.backgroundColor = fill === 'none' ? 'transparent' : fill || ''
      const dark = first.theme === 'dark'
      const chrome = dark
        ? { card: '#18181b', border: '#3f3f46', foreground: '#fafafa', muted: '#27272a', accent: '#a78bfa' }
        : { card: '#ffffff', border: '#e4e4e7', foreground: '#09090b', muted: '#f4f4f5', accent: '#7c3aed' }
      for (const [name, fallback] of Object.entries(chrome)) {
        const color = first.props['var.' + name] || fallback
        theme.style.setProperty('--' + name, color === 'none' ? 'transparent' : color)
      }
      const header = resources.deck
        .replace('/*THEME*/', () => 'body{' + theme.style.cssText + '}')
        .replace('/*FONTS*/', () => fontStyles())
        .replace('<title>Sceno slides</title>', () => title.outerHTML)
      blob = new Blob([header, ...slides, '</main></body></html>'], { type: 'text/html' })
    }
    const a = document.createElement('a')
    a.href = URL.createObjectURL(blob)
    a.download = file + '.' + format
    a.click()
    setTimeout(() => URL.revokeObjectURL(a.href), 30000)
  } catch (e) {
    notify(e.message)
  }
}
for (const btn of document.querySelectorAll('[data-format]')) btn.onclick = () => download(btn.dataset.format)
const requested = new URLSearchParams(location.search).get('example')
const initial = Object.hasOwn(resources.templates, requested) ? requested : 'orders.kdl'
restore({ source: resources.templates[initial], name: initial, index: 0, pos: 0 })
