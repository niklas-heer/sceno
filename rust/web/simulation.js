const $ = (id) => document.getElementById(id)
const seed = JSON.parse($('seed').textContent)
// Capture the pristine document once, before the first tick. A saved file
// starts paused with just the current settings and queue, never a live DOM.
const original = '<!doctype html>\n' + document.documentElement.outerHTML
const embedded = location.href === 'about:srcdoc' && config.embedded
const number = (value) => value.toLocaleString('en-US')
const clock = (seconds) =>
  [Math.floor(seconds / 60), seconds % 60].map((n) => String(n).padStart(2, '0')).join(':')
const workerURL = URL.createObjectURL(new Blob([config.worker], { type: 'text/javascript' }))
const engine = new Worker(workerURL)
const motion = matchMedia('(prefers-reduced-motion: reduce)')
let model,
  lastInput,
  rendered,
  elapsed,
  samples,
  generated,
  playing,
  timer,
  request = 0,
  pending,
  queuedStep
const ranges = ['traffic', 'capacity']
const series = document.querySelector('.chart')
for (let i = 0; i < 6; i++) $('rack').append(document.createElement('span'))

function controls() {
  for (const key of ranges) {
    const input = $(key)
    input.value = model[key]
    input.style.setProperty(
      '--amount',
      (100 * (input.valueAsNumber - input.min)) / (input.max - input.min) + '%',
    )
    const value = number(model[key]) + ' req/s'
    document.querySelector('output[for=' + key + ']').textContent = value
    input.setAttribute('aria-valuetext', number(model[key]) + ' requests per second')
  }
  for (const button of document.querySelectorAll('[data-rate]'))
    button.setAttribute('aria-pressed', Number(button.dataset.rate) === model.traffic)
  $('workers').textContent = model.workers
  $('auto').checked = !!model.auto
  $('more').disabled = !!model.auto || model.workers >= 6
  $('less').disabled = !!model.auto || model.workers <= 1
  Array.from($('rack').children).forEach((el, i) => el.classList.toggle('active', i < model.workers))
}

function advice(data) {
  const headroom = data.capacity * data.workers - data.traffic
  const needed = Math.ceil(data.traffic / data.capacity)
  if (needed > 6) return 'Even six workers would fall behind. Raise capacity or lower traffic.'
  if (model.auto && data.workers < 6 && data.queued > headroom)
    return 'Autoscale will add a worker on the next step.'
  if (headroom < 0) {
    const added = needed - data.workers
    const extra = added === 1 ? 'one more worker' : added + ' more workers'
    return 'You need ' + extra + ' to keep up.'
  }
  if (!data.queued)
    return headroom
      ? number(headroom) + ' req/s of spare capacity.'
      : 'At capacity. A spike will leave requests waiting.'
  if (!headroom)
    return data.workers === 6
      ? 'All six workers are busy. Raise capacity per worker or lower traffic to clear the queue.'
      : 'Add capacity to clear the queue.'
  return 'At this rate the queue will clear in ' + number(Math.ceil(data.queued / headroom)) + ' s.'
}

function queueStatus(net, queued) {
  if (!queued && net < 0) return 'Queue cleared'
  if (net > 0) return 'Growing · +' + number(net) + '/s'
  if (net < 0) return 'Draining · −' + number(-net) + '/s'
  return queued ? 'Holding steady' : 'Keeping up'
}

function chart(data) {
  const net = data.traffic - data.processed
  $('advice').textContent = advice(data)
  $('inflow').textContent = number(data.traffic) + '/s'
  $('waiting').textContent = number(data.queued)
  $('active').textContent = data.workers + (data.workers === 1 ? ' worker' : ' workers')
  const label = queueStatus(net, data.queued)
  if ($('status').textContent !== label) $('status').textContent = label
  series.classList.toggle('growing', net > 0)
  $('time').textContent = clock(elapsed)
  $('queued').textContent = number(data.queued)
  $('rate').textContent = number(data.processed)
  $('total').textContent = number(data.capacity * data.workers)
  $('load').textContent = data.utilization + '%'
  $('bar').style.setProperty('--load', data.utilization + '%')
  $('bar').style.setProperty('--fill', net > 0 ? '#cb5439' : '#11806a')
  const peak = Math.max(1, ...samples)
  const span = Math.max(10, samples.length - 1)
  const points = samples.map((value, i) => [(640 * i) / span, 96 - (90 * value) / peak])
  const path = 'M' + points.join('L')
  $('line').setAttribute('d', path)
  $('area').setAttribute('d', path + 'V96H0Z')
  $('start').textContent = clock(elapsed - samples.length + 1)
  $('end').textContent =
    clock(elapsed - samples.length + 1 + span) + ' · Peak ' + number(Math.max(...samples))
}

function animate() {
  const svg = $('diagram').querySelector('svg')
  if (!svg) return
  svg.querySelectorAll('.packet').forEach((el) => el.remove())
  if (!playing || motion.matches) return
  for (const edge of svg.querySelectorAll('path[data-edge]')) {
    const rate = edge.dataset.edge === '0' ? rendered.traffic : rendered.processed
    const duration = 1.65 - Math.min(1, rate / 9000)
    for (let i = 0; i < 2; i++) {
      const packet = document.createElementNS(svg.namespaceURI, 'circle')
      const travel = document.createElementNS(svg.namespaceURI, 'animateMotion')
      packet.setAttribute('class', 'packet')
      packet.setAttribute('r', '5')
      packet.setAttribute('fill', '#0d7563')
      travel.setAttribute('path', edge.getAttribute('d'))
      travel.setAttribute('dur', duration + 's')
      travel.setAttribute('begin', (-i * duration) / 2 + 's')
      travel.setAttribute('repeatCount', 'indefinite')
      packet.append(travel)
      svg.append(packet)
    }
  }
}

function paint(text) {
  const next = drawing(text)
  const current = $('diagram').querySelector('svg')
  if (!current) {
    $('diagram').replaceChildren(next)
  } else {
    // All three cards and both routes are fixed by the model. Change just
    // the affected cards so the packets keep moving across ticks.
    for (const card of next.querySelectorAll('[data-node]')) {
      const old = current.querySelector('[data-node="' + card.dataset.node + '"]')
      if (!old.isEqualNode(card)) old.replaceWith(card)
    }
  }
}

function play(value) {
  clearInterval(timer)
  playing = value
  $('play').querySelector('span').textContent = value ? 'Pause' : 'Play'
  $('symbol').setAttribute('d', value ? 'M8 5v14M16 5v14' : 'M6 4v16l13-8Z')
  $('step').disabled = value || !!pending
  if (value)
    timer = setInterval(() => {
      if (!pending) evaluate(1)
    }, 1000)
  animate()
}

function inputText(params) {
  return Object.entries(params)
    .map(([key, value]) => key + ' ' + value)
    .join('\n')
}
function evaluate(seconds) {
  controls()
  $('snapshot').disabled = $('save').disabled = $('step').disabled = true
  if (pending) {
    queuedStep = seconds
    return
  }
  const params = { ...model, seconds }
  const input = inputText(params)
  pending = { id: ++request, seconds, params }
  engine.postMessage({ id: request, script: config.script, input, simulation: true })
}
function fail(message) {
  pending = null
  queuedStep = undefined
  play(false)
  if (lastInput) {
    // Restore the controls behind the last exportable frame.
    model = {
      traffic: rendered.traffic,
      capacity: rendered.capacity,
      workers: rendered.workers,
      queued: rendered.queued,
      auto: lastInput.auto,
    }
    controls()
    $('snapshot').disabled = $('save').disabled = false
  }
  $('error').textContent = message
  $('error').hidden = false
}
engine.onerror = () => {
  fail(
    embedded
      ? 'The simulation stopped. Reopen Traffic lab to restart it.'
      : 'The simulation stopped. Reload this page to restart it.',
  )
  for (const control of document.querySelectorAll('.controls :is(button,input),.playback button'))
    control.disabled = true
}
engine.onmessage = ({ data }) => {
  if (data.id !== pending?.id) return
  const task = pending
  pending = null
  if (queuedStep !== undefined) {
    const next = queuedStep
    queuedStep = undefined
    return evaluate(next)
  }
  if (data.error) return fail(data.error)
  try {
    const state = JSON.parse(data.generated.split('\n', 1)[0].slice(3))
    const changed = rendered?.traffic !== state.traffic || rendered?.processed !== state.processed
    paint(data.svg)
    rendered = state
    model.workers = state.workers
    model.queued = state.queued
    generated = data.generated
    lastInput = task.params
    if (task.seconds) {
      elapsed++
      samples.push(state.queued)
      if (samples.length > 61) samples.shift()
    }
    controls()
    if (changed) animate()
    chart(state)
    $('error').hidden = true
    $('step').disabled = playing
    $('snapshot').disabled = $('save').disabled = false
  } catch (error) {
    fail(error.message)
  }
}

function reset(start) {
  const { traffic, capacity, workers, queued, auto } = seed
  model = { traffic, capacity, workers, queued, auto }
  samples = seed.history ? [...seed.history] : [queued]
  elapsed = seed.elapsed ?? 0
  play(start)
  evaluate(seed.seconds || 0)
}
function adjust(changes) {
  Object.assign(model, changes)
  // Keep the requested second when a control changes during an in-flight tick.
  evaluate(queuedStep ?? pending?.seconds ?? 0)
}
for (const key of ranges) {
  const slider = $(key)
  const stride = key === 'traffic' ? 100 : 50
  const hint = 'Arrow keys adjust by ' + stride + '. Hold Shift for single requests.'
  slider.title = hint
  slider.setAttribute('aria-description', hint)
  // Keep the full 1–10,000 range and exact saved rates, including the endpoints.
  const snapped = (value) => Math.max(+slider.min, Math.min(+slider.max, Math.round(value / stride) * stride))
  let dragging = false
  slider.onkeydown = (e) => {
    const direction = { ArrowUp: 1, ArrowRight: 1, ArrowDown: -1, ArrowLeft: -1 }[e.key]
    if (!direction) return
    dragging = false
    if (e.shiftKey) return
    e.preventDefault()
    const towards = direction > 0 ? Math.floor : Math.ceil
    adjust({ [key]: snapped((towards(slider.valueAsNumber / stride) + direction) * stride) })
  }
  slider.onpointerdown = (e) => {
    dragging = !e.shiftKey
  }
  slider.onblur =
    slider.onpointerup =
    slider.onpointercancel =
    slider.onlostpointercapture =
      () => {
        dragging = false
      }
  slider.oninput = () => adjust({ [key]: dragging ? snapped(slider.valueAsNumber) : slider.valueAsNumber })
}
for (const button of document.querySelectorAll('[data-rate]'))
  button.onclick = () => adjust({ traffic: Number(button.dataset.rate) })
$('more').onclick = () => adjust({ workers: model.workers + 1 })
$('less').onclick = () => adjust({ workers: model.workers - 1 })
$('auto').onchange = () => adjust({ auto: Number($('auto').checked) })
$('reset').onclick = () => reset(false)
$('step').onclick = () => evaluate(1)
$('play').onclick = () => play(!playing)
motion.onchange = animate
document.onvisibilitychange = () => {
  if (document.hidden) play(false)
}
window.onpagehide = (e) => {
  play(false)
  // A page in the back-forward cache can resume with this worker.
  if (!e.persisted) {
    engine.terminate()
    URL.revokeObjectURL(workerURL)
  }
}
function save(text, name, type) {
  const a = document.createElement('a')
  a.href = URL.createObjectURL(new Blob([text], { type }))
  a.download = name
  a.click()
  setTimeout(() => URL.revokeObjectURL(a.href), 30000)
}
$('save').onclick = () => {
  // Replay the last input to reproduce the frame exactly, including the
  // extra requests processed in a tick that emptied the queue.
  const snapshot = {
    ...lastInput,
    paused: true,
    elapsed: elapsed - lastInput.seconds,
    history: lastInput.seconds ? samples.slice(0, -1) : samples,
  }
  const html = original.replace(
    $('seed').outerHTML,
    () => '<script type="application/json" id="seed">' + JSON.stringify(snapshot) + '<\/script>',
  )
  save(html, 'traffic.simulation.html', 'text/html')
}
$('snapshot').onclick = () => {
  if (embedded)
    parent.postMessage({ type: 'sceno:snapshot', text: generated, input: inputText(lastInput) }, '*')
  else save(generated, 'traffic.kdl', 'text/plain')
}
if (embedded) {
  $('close').hidden = false
  $('snapshot').textContent = 'Edit snapshot'
  $('snapshot').title = 'Open this diagram in Studio. Undo restores your source.'
  $('close').onclick = () => parent.postMessage('sceno:close-lab', '*')
  document.onkeydown = (e) => {
    if (e.key === 'Escape') $('close').click()
  }
}
reset(!seed.paused && !motion.matches)
