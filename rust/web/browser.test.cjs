const assert = require('node:assert/strict')
const { createRequire } = require('node:module')
const { execFileSync, spawnSync } = require('node:child_process')
const fs = require('node:fs')
const path = require('node:path')
const { pathToFileURL } = require('node:url')
const test = require('node:test')
const browserRequire = createRequire(path.resolve(__dirname, '../../website/browser.test.cjs'))
const { chromium, webkit } = browserRequire('playwright')
const axe = browserRequire('axe-core')
const root = path.resolve(__dirname, '../..')
const target = path.resolve(root, 'rust/target')
const engine = path.join(target, 'release/sceno')
const tmp = fs.mkdtempSync(path.join(target, 'browser-'))
test.after(() => fs.rmSync(tmp, { recursive: true, force: true }))
const errors = []
let browser, p
test.before(async () => {
  browser = await (process.env.SCENO_WEBKIT === '1' ? webkit : chromium).launch()
  p = await browser.newPage({
    offline: process.env.SCENO_WEBKIT !== '1',
    viewport: { width: 1360, height: 800 },
  })
  p.setDefaultTimeout(5000)
  p.on('pageerror', (e) => errors.push(e.message))
  p.on('request', (req) => {
    if (/^https?:/.test(req.url())) errors.push(req.url())
  })
  p.on('console', (m) => {
    if (m.type() === 'error') errors.push(m.text().slice(0, 200))
  })
  // WebKit's offline flag blocks even file URLs. Block all network requests separately.
  await p.route(/^https?:/, (route) => route.abort())
  await p.goto(pathToFileURL(path.join(target, 'sceno-studio.html')).href)
  await ready()
})
test.after(async () => {
  await browser?.close()
  assert.deepEqual(errors, [])
})
const ready = () => p.waitForFunction(() => document.querySelector('#paper:not([inert]) svg'))
const source = () => p.inputValue('#source')
const fill = async (text) => {
  await p.fill('#source', text)
  await ready()
}

test('offline worker and native Rust agree on every report and SVG', async () => {
  const results = []
  const cases = {
    ...require('../tests/contract.json'),
    'rust/examples/illustrated.kdl': { exit: 0, ok: true },
    illustratedDeck: {
      exit: 0, ok: true,
      source: `diagram style=illustrated theme=dark {
        slide "Request" {
          shape box a "API" icon=api
        }
        slide "Processing" {
          shape box a "API" icon=api
          shape box b "Queue" icon=queue below=a
          shape box c "Worker" icon=cpu below=b
          edge a -> b
          edge b -> c
        }
      }`,
    },
  }
  for (const [name, ref] of Object.entries(cases)) {
    const file = ref.source ? path.join(tmp, 'input.kdl') : path.join(root, name)
    if (ref.source) fs.writeFileSync(file, ref.source)
    const validation = spawnSync(engine, ['validate', '-i', file, '--compact'], {
      maxBuffer: 32 * 1024 * 1024,
    })
    assert.equal(validation.status, ref.exit, name)
    const native = JSON.parse(validation.stdout)
    const data = await p.evaluate(
      async (source) => {
        const start = performance.now()
        const data = await run({ source })
        return { ...data, ms: performance.now() - start }
      },
      fs.readFileSync(file, 'utf8'),
    )
    assert.deepEqual(data.report, native, name)
    assert.equal(native.ok, ref.ok, name)
    if (!native.ok) {
      assert.deepEqual(data.svgs, [], name)
      continue
    }
    const base = path.join(tmp, 'frame')
    execFileSync(engine, ['render', '-i', file, '-o', base, '-format', 'svg'], { stdio: 'pipe' })
    assert.equal(data.svgs.length, native.slides.length)
    for (const [i, svg] of data.svgs.entries()) {
      const suffix = data.svgs.length === 1 ? '' : '-' + (i + 1)
      assert.equal(
        svg,
        fs.readFileSync(base + suffix + '.svg', 'utf8').replace(/<style>.*?<\/style>/s, ''),
        name,
      )
      await p.evaluate((svg) => drawing(svg).localName, svg)
    }
    if (name.endsWith('.kdl')) results.push(data.ms)
  }
  results.sort((a, b) => a - b)
  console.log('Warm worker evaluation in ms', {
    count: results.length,
    median: results[Math.floor(results.length / 2)],
    p95: results[Math.ceil(results.length * 0.95) - 1],
  })
})

test('keyboard and assistive technology have named controls', async () => {
  await p.evaluate(axe.source)
  for (const scope of ['main', 'dialog']) {
    if (scope === 'dialog') await p.click('#morrow')
    const issues = await p.evaluate(async () =>
      (await axe.run()).violations.map((v) => [v.id, v.nodes.map((n) => n.target)]),
    )
    assert.deepEqual(issues, [], scope)
  }
  await p.keyboard.press('Escape')
})

test('placement controls, drag, comments and undo', async () => {
  const initial = await source()
  await p.click('[data-node="email"]')
  await p.selectOption('#direction', 'below')
  await p.selectOption('#anchor', 'queue')
  await p.click('#apply')
  await ready()
  assert.match(await source(), /email .*below=queue/)
  assert.equal(await p.isVisible('#placement'), true)
  assert.equal(await p.inputValue('#anchor'), 'queue')
  assert.equal(await p.inputValue('#direction'), 'below')
  await p.click('#undo')
  await ready()
  assert.equal(await source(), initial)
  const text = 'diagram {\n shape box a "A"\n shape box b "URL // dx=9" rightOf=a // keep me\n}'
  await fill(text)
  const box = await p.locator('[data-node="b"]').boundingBox()
  const x = box.x + box.width / 2,
    y = box.y + box.height / 2
  await p.mouse.move(x, y)
  await p.mouse.down()
  await p.mouse.move(x + 18, y + 28, { steps: 5 })
  await p.mouse.up()
  await ready()
  assert.match(await source(), /"URL \/\/ dx=9" rightOf=a dx=\d+ dy=\d+ \/\/ keep me/)
  await p.keyboard.press('Control+z')
  await ready()
  assert.equal(await source(), text)
  await p.keyboard.press('Control+Shift+z')
  await ready()
  assert.notEqual(await source(), text)
})

async function dragNode(id, offset) {
  const box = await p.locator('[data-node="' + id + '"]').boundingBox()
  const x = box.x + box.width / 2,
    y = box.y + box.height / 2
  await p.mouse.move(x, y)
  await p.mouse.down()
  await p.mouse.move(x + offset, y, { steps: 3 })
  await p.mouse.up()
  await ready()
}

test('click jitter, unavailable anchors and shared statements leave the source intact', async () => {
  const text = 'diagram {\n shape box a "A" edge a -> b\n shape box b "B" rightOf=a\n}'
  await fill(text)
  await dragNode('a', 2)
  assert.match(await p.innerText('#notice'), /independent anchor/)
  assert.equal(await source(), text)
  await dragNode('a', -24)
  assert.match(await p.innerText('#notice'), /own line/)
  assert.equal(await source(), text)
})

test('rejected drops leave the canvas interactive and create no edit', async () => {
  const text = 'diagram layout=free {\n shape box a "A" x=10 y=10\n shape box b "B" x=220 y=10//keep\n}'
  await fill(text)
  const a = await p.locator('[data-node=a]').boundingBox()
  const b = await p.locator('[data-node=b]').boundingBox()
  await dragNode('b', a.x - b.x)
  assert.match(await p.innerText('#notice'), /Move cancelled/)
  assert.equal(await source(), text)
  await dragNode('b', -24)
  assert.notEqual(await source(), text)
  assert.equal(await p.isVisible('#notice'), false)
  assert.match(await source(), /y=10 \/\/keep/)
  await p.click('#undo')
  await ready()
  assert.equal(await source(), text)
})

test('invalid input keeps the last image inert and prevents stale downloads', async () => {
  await p.fill('#source', 'diagram {\n shape box a "A" below=missing\n}')
  await p.waitForSelector('#stale')
  await p.waitForSelector('#issues button')
  assert.equal(await p.locator('#paper').getAttribute('inert'), '')
  for (const format of ['svg', 'png', 'html']) {
    assert.equal(await p.isDisabled('[data-format=' + format + ']'), true)
  }
  assert.equal(await p.isDisabled('[data-format=kdl]'), false)
  await fill('diagram {\n shape box a "<title> & text"\n}')
  assert.match(await p.innerText('#paper'), /<title> & text/)
  assert.equal(await p.locator('#paper script').count(), 0)
})

test('generate a Morrow component only on request, then undo', async () => {
  const initial = await source()
  await p.click('#morrow')
  const data = await p.inputValue('#data')
  await p.fill('#data', 'bogus hello')
  await p.click('#generate')
  await p.waitForSelector('#failure:not(:empty)')
  assert.equal(await source(), initial)
  await p.fill('#data', data)
  await p.click('#generate')
  await p.waitForSelector('#generator', { state: 'hidden' })
  await ready()
  assert.equal(
    (await source()).trim(),
    fs.readFileSync(path.join(root, 'rust/examples/deploy-flow.kdl'), 'utf8').trim(),
  )
  const generated = await source()
  await p.focus('#source')
  await p.evaluate(() => {
    const field = document.querySelector('#source')
    field.setSelectionRange(field.value.length, field.value.length)
  })
  await p.keyboard.type(' //' + 'x'.repeat(100))
  await ready()
  assert.notEqual(await source(), generated)
  await p.keyboard.press('Control+z')
  await ready()
  assert.equal(await source(), generated)
  await p.click('#undo')
  await ready()
  assert.equal(await source(), initial)
})

test('slide selection, local import and real downloads', async () => {
  await p.setInputFiles('#file', path.join(root, 'examples/slides-dark.kdl'))
  await p.waitForSelector('#next')
  await p.click('#next')
  assert.match(await p.innerText('#index'), /2 \/ 2/)
  for (const fmt of ['kdl', 'png', 'svg', 'html']) {
    await p.click('#export')
    const wait = p.waitForEvent('download')
    await p.click('[data-format=' + fmt + ']')
    const download = await wait
    const bytes = fs.readFileSync(await download.path())
    if (fmt === 'kdl') assert.equal(bytes.toString(), await source())
    if (fmt === 'png') {
      assert.equal(bytes.readUInt32BE(16), 3840)
      assert.equal(bytes.readUInt32BE(20), 2160)
    }
    if (fmt === 'svg') {
      assert.match(bytes.toString(), /font-weight:\s*600;\s*src:\s*url\(/)
      assert.match(bytes.toString(), /The Inter Project Authors/)
      assert.match(bytes.toString(), /Example code/)
    }
    if (fmt === 'html') {
      const html = bytes.toString()
      assert.equal(html.match(/<section>/g).length, 2)
      assert.equal(html.match(/@font-face/g).length, 4)
      assert.match(html, /<svg /)
      assert.match(html, /Example code/)
      assert.doesNotMatch(html, /<img /)
    }
  }
})

test('small screens and keyboard selection', async () => {
  await p.setViewportSize({ width: 390, height: 844 })
  await p.click('#examples')
  await p.locator('#library').getByText('orders.kdl', { exact: true }).click()
  await ready()
  await p.locator('[data-node="email"]').press('Enter')
  await p.waitForSelector('#placement')
  assert.equal(await p.evaluate(() => document.documentElement.scrollWidth), 390)
  await p.keyboard.press('Escape')
  await p.click('#focus')
  assert.equal(await p.isVisible('#source'), false)
  await p.click('#focus')
  assert.equal(await p.isVisible('#source'), true)
})
test('a verified move repairs one line and supports undo', async () => {
  const text = 'diagram layout=free {\n shape box a "A" x=10 y=10\n shape box b "B" x=20 y=20 // note\n}'
  await p.fill('#source', text)
  await p.locator('#issues .review').first().click()
  await p.waitForSelector('#repair')
  assert.equal(await source(), text)
  assert.match(await p.innerText('#after'), /x=104/)
  await p.click('#accept')
  await ready()
  assert.equal(await source(), text.replace('x=20', 'x=104'))
  await p.click('#undo')
  assert.equal(await source(), text)
  await p.waitForSelector('#issues .review')
})

test('review refuses a move that would cover another shape', async () => {
  const text =
    'diagram layout=free {\n shape box a "A" x=10 y=10\n shape box b "B" x=20 y=20\n shape box c "C" x=130 y=20\n}'
  await p.fill('#source', text)
  await p.locator('#issues .review').filter({ hasText: 'x=104' }).click()
  await p.locator('#notice').filter({ hasText: 'structural finding' }).waitFor()
  assert.equal(await p.isVisible('#repair'), false)
  assert.equal(await source(), text)
  assert.equal(await p.locator('#issues .review').count(), 2)
})

test('repair two independent collisions one at a time', async () => {
  const text =
    'diagram layout=free {\n shape box a "A" x=10 y=10\n shape box b "B" x=20 y=20\n shape box c "C" x=400 y=10\n shape box d "D" x=410 y=20\n}'
  await p.fill('#source', text)
  for (const move of ['x=104', 'x=494']) {
    await p.locator('#issues .review').filter({ hasText: move }).click()
    await p.waitForSelector('#repair')
    await p.click('#accept')
  }
  await ready()
  assert.equal(await source(), text.replace('x=20', 'x=104').replace('x=410', 'x=494'))
})

test('walkthrough plays offline in Studio and exports reusable interactive HTML', async () => {
  await p.setViewportSize({ width: 1280, height: 760 })
  await p.click('#examples')
  await p.locator('#library').getByText('worker-outage.kdl').click()
  await ready()
  const original = await source()
  await p.click('#present')
  const player = p.frameLocator('#player iframe')
  await player.locator('#stage svg').waitFor()
  assert.equal(await player.locator('h1').innerText(), 'Normal operation')
  const incoming = player.locator('[data-node="incoming"]')
  const first = await incoming.boundingBox()
  assert.equal(await player.locator('.packet').count(), 2)
  await p.keyboard.press('ArrowRight')
  await player.locator('h1', { hasText: 'Worker offline' }).waitFor()
  assert.equal(await player.locator('[data-edge="0"]').evaluate((el) => el.getAnimations().length), 0)
  assert.equal(await player.locator('.packet').count(), 1)
  assert.equal(await player.locator('h1').innerText(), 'Worker offline')
  assert.equal(await player.locator('#metric').getAttribute('aria-label'), 'Queued jobs · 0 → 1,200')
  assert.deepEqual(await incoming.boundingBox(), first)
  await player.locator('#flow').click()
  assert.equal(await player.locator('.packet').count(), 0)
  await player.locator('#flow').press('End')
  assert.equal(await player.locator('h1').innerText(), 'Scale out')
  assert.equal(await player.locator('[data-node="worker-3"]').count(), 1)
  await player.locator('#play').click()
  await player.locator('#play').press('Escape')
  await p.waitForSelector('#player', { state: 'hidden' })
  await player.locator('#stage').waitFor({ state: 'detached' })
  assert.equal(await source(), original)
  await p.click('#export')
  const wait = p.waitForEvent('download')
  await p.click('[data-format=walkthrough]')
  const download = await wait
  assert.equal(download.suggestedFilename(), 'worker-outage.walkthrough.html')
  const targetFile = path.join(tmp, 'studio.walkthrough.html')
  await download.saveAs(targetFile)
  const html = fs.readFileSync(targetFile, 'utf8')
  assert.equal(html.match(/<template /g)?.length, 4)
  assert.doesNotMatch(html, /wasm_bindgen|pub fn expand|<script src=/)
  const native = path.join(tmp, 'cli.walkthrough.html')
  execFileSync(engine, ['render', '-i', path.join(root, 'rust/examples/worker-outage.kdl'), '-o', native])
  for (const file of [targetFile, native]) {
    const page = await browser.newPage({ offline: process.env.SCENO_WEBKIT !== '1' })
    page.setDefaultTimeout(4500)
    page.on('pageerror', (e) => errors.push(e.message))
    await page.route(/^https?:/, (route) => {
      errors.push(route.request().url())
      return route.abort()
    })
    try {
      await page.emulateMedia({ reducedMotion: 'reduce' })
      await page.goto(pathToFileURL(file).href)
      await page.waitForSelector('#stage svg')
      assert.deepEqual(
        await page.locator('template').evaluateAll((nodes) => nodes.map((el) => el.dataset.durationMs || '')),
        ['', '1500', '6000', '600'],
      )
      assert.equal(await page.locator('.packet').count(), 0)
      assert.ok((await page.title()).includes('Worker outage'))
      await page.keyboard.press('ArrowRight')
      assert.equal(await page.innerText('h1'), 'Worker offline')
      assert.equal(await page.innerText('#metric strong'), '1,200')
      assert.ok((await page.innerText('#copy p')).includes('1,200'))
      assert.equal(await page.getAttribute('#next', 'disabled'), null)
      await page.keyboard.press('End')
      assert.equal(await page.innerText('h1'), 'Scale out')
      assert.ok(await page.isDisabled('#next'))
      await page.click('#play')
      assert.equal(await page.innerText('h1'), 'Normal operation')
      assert.equal(await page.getAttribute('#play', 'aria-label'), 'Pause')
      await page.click('#play')
      assert.equal(await page.getAttribute('#play', 'aria-label'), 'Play')
      await page.evaluate(axe.source)
      assert.deepEqual(await page.evaluate(async () => (await axe.run()).violations.map((v) => v.id)), [])
      await page.setViewportSize({ width: 390, height: 844 })
      await page.waitForFunction(
        () =>
          document.querySelector('#stage').scrollWidth <= document.querySelector('#stage').clientWidth + 1,
      )
      assert.equal(await page.evaluate(() => document.documentElement.scrollWidth), 390)
      await page.click('#zoom')
      assert.equal(await page.getAttribute('#zoom', 'aria-pressed'), 'true')
      assert.ok(await page.evaluate(() => document.querySelector('#stage').scrollWidth > 390))
    } finally {
      await page.close()
    }
  }
})

test('walkthrough generation uses editable inputs and preserves drafts and source on undo', async () => {
  const initial = await source()
  await p.click('#morrow')
  assert.equal(await p.inputValue('#component'), 'worker-outage')
  await p.selectOption('#component', 'deploy-flow')
  const deploy = await p.inputValue('#data')
  await p.selectOption('#component', 'worker-outage')
  await p.fill('#data', 'incoming 100\ncapacity 250\noutage 7\nreplicas 1')
  await p.selectOption('#component', 'deploy-flow')
  assert.equal(await p.inputValue('#data'), deploy)
  await p.selectOption('#component', 'worker-outage')
  await p.click('#generate')
  await p.waitForSelector('#generator', { state: 'hidden' })
  await ready()
  assert.match(await source(), /700/)
  assert.equal(await p.innerText('#index'), '1 / 4')
  await p.click('#present')
  const player = p.frameLocator('#player iframe')
  await player.locator('#next').click()
  assert.match(await player.locator('p').innerText(), /700/)
  assert.equal(await player.locator('#metric').getAttribute('aria-label'), 'Queued jobs · 0 → 700')
  await player.locator('#exit').click()
  await p.click('#undo')
  await ready()
  assert.equal(await source(), initial)
})

test('walkthrough autoplay and dark transparent diagrams work without a mouse', async () => {
  await fill(`diagram theme=dark transparent=true {
    slide "One" {
      shape box a "A" at=0,0
    }
    slide "Two" caption="Waiting" meter="Count" start=2 end=8 durationMs=100 {
      shape box a "A" at=0,0
    }
  }`)
  await p.click('#present')
  const player = p.frameLocator('#player iframe')
  await player.locator('#stage svg').waitFor()
  assert.equal(
    await player.locator('#stage').evaluate((el) => getComputedStyle(el).backgroundColor),
    'rgb(9, 9, 11)',
  )
  await p.keyboard.press('Space')
  assert.equal(await player.locator('#play').getAttribute('aria-label'), 'Pause')
  await player.locator('h1', { hasText: 'Two' }).waitFor({ timeout: 9500 })
  await player.locator('#metric strong', { hasText: '8' }).waitFor()
  assert.equal(await player.locator('#play').getAttribute('aria-label'), 'Replay')
  await p.keyboard.press('Escape')
  await p.waitForSelector('#player', { state: 'hidden' })
})

test('Studio links open bundled website examples and ignore unknown filenames', async () => {
  const url = pathToFileURL(path.join(target, 'sceno-studio.html'))
  for (const name of ['services', 'approval', 'events', 'illustrated', 'missing']) {
    url.searchParams.set('example', name + '.kdl')
    await p.goto(url.href)
    await ready()
    const file = name === 'missing' ? 'rust/examples/orders.kdl'
      : name === 'illustrated' ? 'rust/examples/illustrated.kdl' : 'website/scenes/' + name + '.kdl'
    assert.equal(await source(), fs.readFileSync(path.join(root, file), 'utf8').trimEnd())
    assert.equal(await p.innerText('#filename'), path.basename(file))
  }
})

test('changing diagram style reflows cards, keeps quoted text, and undoes in one step', async () => {
  const text = 'diagram title="A style=sketch guide" { // style=old\n  shape box a "API" icon=server\n}'
  await fill(text)
  const width = () => p.locator('[data-node="a"] rect').first().evaluate((el) => el.width.baseVal.value)
  const original = await width()
  await p.selectOption('#cardStyle', 'illustrated')
  await p.waitForFunction(() => document.querySelector('#source').value.includes('style=illustrated'))
  await ready()
  assert.equal(await source(), text.replace('diagram ', 'diagram style=illustrated '))
  assert.ok((await width()) > original)
  await p.click('#undo')
  await ready()
  assert.equal(await source(), text)
  assert.equal(await p.inputValue('#cardStyle'), 'polished')
  await p.click('#redo')
  await ready()
  assert.equal(await p.inputValue('#cardStyle'), 'illustrated')
  await p.selectOption('#cardStyle', 'polished')
  await p.waitForFunction(() => document.querySelector('#source').value.includes('style=polished'))
  await ready()
  assert.equal(await width(), original)
})

test('style changes also work with standalone statements', async () => {
  const shape = 'shape box db "Store" icon=database'
  for (const prefix of ['', 'style "polished" // keep this\n']) {
    await fill(prefix + shape)
    await p.selectOption('#cardStyle', 'illustrated')
    await p.waitForFunction(() => document.querySelector('#source').value.startsWith('style illustrated'))
    await ready()
    assert.equal(await source(), 'style illustrated' + (prefix ? ' // keep this' : '') + '\n' + shape)
  }
})

test('edit checks dispatch immediately and collapse a burst to the newest version', async () => {
  const values = await p.evaluate(async () => {
    const calls = []
    const actual = run
    let release
    const gate = new Promise((resolve) => {
      release = resolve
    })
    run = async (payload) => {
      calls.push(payload.source)
      await gate
      return actual(payload)
    }
    try {
      for (let i = 0; i < 18; i++) {
        source.value = 'shape box nodeId "Version ' + i + '"'
        source.dispatchEvent(new Event('input'))
      }
      const immediate = calls.length
      const locked = paper.inert
      release()
      while (checking) await new Promise((resolve) => setTimeout(resolve, 10))
      return { immediate, locked, calls }
    } finally {
      run = actual
    }
  })
  assert.equal(values.immediate, 1)
  assert.ok(values.locked)
  assert.deepEqual(values.calls, ['shape box nodeId "Version 0"', 'shape box nodeId "Version 17"'])
  assert.match(await p.innerText('#paper'), /Version 17/)
})

test('drag previews reroutes, snaps to a relative statement and cancels cleanly', async () => {
  const text = 'diagram gap=36 {\n  shape box a "A"\n  shape box b "B" rightOf=a // keep\n  edge a -> b\n}'
  await fill(text)
  const { x, y, tx, ty, route } = await p.evaluate(() => {
    const svg = paper.querySelector('svg')
    const bounds = (id) => svg.querySelector('[data-node=' + id + ']').getBoundingClientRect()
    const a = bounds('a'),
      b = bounds('b')
    return {
      x: b.x + b.width / 2,
      y: b.y + b.height / 2,
      tx: a.x + a.width / 2,
      ty: a.bottom + 36 * svg.getScreenCTM().a + b.height / 2,
      route: svg.querySelector('[data-edge]').getAttribute('d'),
    }
  })
  const drag = async () => {
    await p.mouse.move(x, y)
    await p.mouse.down()
    await p.mouse.move(tx + 32, ty)
    await p.waitForSelector('.targets rect')
    await p.mouse.move(tx + 2, ty - 1)
    await p.waitForSelector('.projection [data-edge]', { state: 'attached' })
    assert.equal(await p.innerText('#dragHint'), 'Below a')
    assert.notEqual(await p.getAttribute('.projection [data-edge]', 'd'), route)
    assert.equal(await source(), text)
  }
  await drag()
  await p.keyboard.down('Alt')
  assert.match(await p.innerText('#dragHint'), /dx=/)
  await p.keyboard.up('Alt')
  await p.keyboard.press('Escape')
  await p.mouse.up()
  assert.equal(await source(), text)
  assert.equal(await p.locator('.projection').count(), 0)
  await drag()
  const rerouted = await p.getAttribute('.projection [data-edge]', 'd')
  await p.mouse.up()
  await ready()
  assert.equal(await source(), text.replace('rightOf=a', 'below=a'))
  assert.equal(await p.getAttribute('#paper [data-edge]', 'd'), rerouted)
  await p.click('#undo')
  await ready()
  assert.equal(await source(), text)
  await p.click('#snap')
  await p.mouse.move(x, y)
  await p.mouse.down()
  await p.mouse.move(tx, ty)
  await p.mouse.up()
  await ready()
  assert.match(await source(), /rightOf=a dx=-\d+ dy=\d+ \/\/ keep/)
  await p.click('#snap')
})

test('the drag overlay flags a blocked drop before the pointer is released', async () => {
  const text = 'diagram layout=free {\n shape box a "A" x=10 y=10\n shape box b "B" x=220 y=10\n}'
  await fill(text)
  const a = await p.locator('[data-node=a]').boundingBox(),
    b = await p.locator('[data-node=b]').boundingBox()
  await p.mouse.move(b.x + b.width / 2, b.y + b.height / 2)
  await p.mouse.down()
  await p.mouse.move(a.x + a.width / 2, a.y + a.height / 2, { steps: 4 })
  await p.waitForSelector('#dragHint.blocked')
  assert.equal(await source(), text)
  await p.mouse.up()
  await ready()
  assert.equal(await source(), text)
})

test('traffic lab steps, scales, exports a paused offline copy and opens an undoable snapshot', async () => {
  const before = await source()
  await p.click('#simulate')
  const lab = p.frameLocator('#lab iframe')
  const control = (id) => lab.locator('#' + id)
  const at = async (id, value) => lab.locator('#' + id, { hasText: value }).waitFor()
  await control('reset').click()
  await at('rate', '2,000')
  await control('step').click()
  await at('queued', '400')
  assert.equal(await control('workers').innerText(), '2')
  const result = p.waitForEvent('download')
  await control('save').click()
  const download = await result
  const exported = path.join(tmp, 'traffic.html')
  await download.saveAs(exported)
  const copy = await browser.newPage()
  copy.setDefaultTimeout(4000)
  try {
    await copy.route(/^https?:/, (route) => route.abort())
    await copy.goto(pathToFileURL(exported).href)
    await copy.waitForSelector('#diagram svg')
    assert.equal(await copy.innerText('#play'), 'Play')
    assert.equal(await copy.innerText('#queued'), '400')
    assert.equal(await copy.isVisible('#close'), false)
    await copy.click('#step')
    await copy.locator('#queued', { hasText: '800' }).waitFor()
    await copy.click('#auto')
    await copy.click('#step')
    await copy.locator('#workers', { hasText: '3' }).waitFor()
    assert.equal(await copy.innerText('#queued'), '200')
    await copy.click('[data-rate="8000"]')
    await copy.click('#step')
    await copy.locator('#workers', { hasText: '4' }).waitFor()
    assert.equal(await copy.innerText('#queued'), '4,200')
    await copy.evaluate(axe.source)
    const issues = await copy.evaluate(async () =>
      (await axe.run()).violations.map((v) => [v.id, v.nodes.map((n) => n.target)]),
    )
    assert.deepEqual(issues, [])
    for (const width of [320, 390, 720, 880, 1360]) {
      await copy.setViewportSize({ width, height: 820 })
      assert.ok(
        await copy.evaluate(() => document.documentElement.scrollWidth <= innerWidth),
        'layout at ' + width,
      )
    }
  } finally {
    await copy.close()
  }
  await control('auto').click()
  await control('step').click()
  await at('workers', '3')
  await at('queued', '0')
  await at('rate', '2,800')
  await control('step').click()
  await at('rate', '2,400')
  await control('snapshot').click()
  await p.waitForSelector('#lab', { state: 'hidden' })
  await ready()
  assert.equal(await source(), fs.readFileSync(path.join(root, 'rust/examples/traffic.kdl'), 'utf8'))
  await p.click('#morrow')
  assert.equal(await p.inputValue('#component'), 'traffic')
  await p.click('#snapshotInput')
  const replay = await p.evaluate(() => run({ script: $('script').value, input: $('data').value }))
  assert.equal(replay.generated, await source())
  await p.keyboard.press('Escape')
  await p.click('#undo')
  await ready()
  assert.equal(await source(), before)
  await p.click('#simulate')
  await control('diagram').locator('svg').waitFor()
  await p.keyboard.press('Escape')
  await p.waitForSelector('#lab', { state: 'hidden' })
  assert.equal(await source(), before)
})

test('reduced motion starts paused and the controls keep the latest settings', async () => {
  const page = await browser.newPage({ reducedMotion: 'reduce' })
  page.setDefaultTimeout(5000)
  try {
    await page.route(/^https?:/, (route) => route.abort())
    await page.goto(pathToFileURL(path.join(target, 'traffic.simulation.html')).href)
    await page.waitForSelector('#diagram svg')
    assert.equal(await page.innerText('#play'), 'Play')
    await page.evaluate(() => {
      document.getElementById('step').click()
      for (let i = 0; i < 80; i++) {
        const input = document.getElementById('traffic')
        input.value = 8000 + i
        input.dispatchEvent(new Event('input'))
      }
    })
    await page.locator('#queued', { hasText: '6,079' }).waitFor()
    assert.equal(await page.innerText('#time'), '00:01')
    await page.click('#more')
    await page.locator('#total', { hasText: '3,000' }).waitFor()
    await page.locator('#capacity').focus()
    await page.keyboard.press('End')
    await page.locator('#total', { hasText: '7,500' }).waitFor()
    assert.equal(await page.innerText('#queued'), '6,079')
    await page.click('#play')
    await page.locator('#time', { hasText: '00:02' }).waitFor()
    assert.equal(await page.locator('.packet').count(), 0)
    await page.click('#reset')
    await page.locator('#total', { hasText: '2,000' }).waitFor()
    assert.equal(await page.innerText('#time'), '00:00')
    assert.equal(await page.innerText('#queued'), '0')
    const result = page.waitForEvent('download')
    await page.click('#snapshot')
    const downloaded = await result
    const saved = fs.readFileSync(await downloaded.path(), 'utf8')
    assert.match(saved, /^\/\/ \{"traffic":2400,"capacity":1000,"workers":2,"queued":0/)
    assert.equal(
      JSON.parse(execFileSync(engine, ['validate', '-i', '-', '--json'], { input: saved })).ok,
      true,
    )
  } finally {
    await page.close()
  }
})

test('guides paint above grouped backgrounds and a rejected preview can be retried on drop', async () => {
  for (const kind of ['lane', 'frame']) {
    await fill(`diagram gap=40 {
      shape ${kind} zone "Zone"
      shape box a "A" parent=zone at=0,0
      shape box b "B" parent=zone at=1,0
      shape box c "C" parent=zone at=2,0
    }`)
    const box = await p.locator('[data-node=b]').boundingBox()
    const x = box.x + box.width / 2,
      y = box.y + box.height / 2
    await p.mouse.move(x, y)
    await p.mouse.down()
    await p.mouse.move(x + 24, y + 1, { steps: 3 })
    await p.waitForSelector('.projected-containers [data-node=zone]')
    assert.ok(
      await p.evaluate(() => {
        const after = (a, b) => !!(a.compareDocumentPosition(b) & Node.DOCUMENT_POSITION_FOLLOWING)
        const guide = paper.querySelector('.guides line')
        return (
          after(paper.querySelector('.projected-containers [data-node=zone]'), guide) &&
          after(guide, paper.querySelector('.projection [data-node=b]'))
        )
      }),
    )
    await p.evaluate(() => {
      const actual = run
      run = async () => {
        run = actual
        throw Error('Preview stopped')
      }
    })
    await p.mouse.move(x + 36, y + 1)
    await p.locator('#dragHint', { hasText: 'Preview stopped' }).waitFor()
    assert.ok(await p.evaluate(() => !!paper.querySelector('[data-node=zone] ~ .guides line')))
    await p.mouse.up()
    await ready()
    assert.match(await source(), /shape box b .* dx=\d+/)
  }
})

test('paused traffic changes keep the queue color, scaling advice and keyboard steps consistent', async () => {
  const page = await browser.newPage({ reducedMotion: 'reduce' })
  page.setDefaultTimeout(5000)
  try {
    await page.goto(pathToFileURL(path.join(target, 'traffic.simulation.html')).href)
    await page.click('[data-rate="8000"]')
    await page.click('#step')
    await page.locator('#queued', { hasText: '6,000' }).waitFor()
    await page.locator('#traffic').press('ArrowUp')
    await page.locator('#status', { hasText: '6,100/s' }).waitFor()
    assert.equal(await page.inputValue('#traffic'), '8100')
    assert.ok(await page.locator('[data-node=queue] [fill="#fde3dd"]').count())
    await page.click('[data-rate="1200"]')
    await page.click('#auto')
    await page.locator('#advice', { hasText: 'Autoscale will add' }).waitFor()
    assert.ok(await page.locator('[data-node=queue] [fill="#fdefd3"]').count())
    await page.locator('#capacity').press('ArrowDown')
    await page.locator('#total', { hasText: '1,900' }).waitFor()
    await page.locator('#capacity').press('Shift+ArrowUp')
    await page.locator('#total', { hasText: '1,902' }).waitFor()
    assert.equal(await page.innerText('#queued'), '6,000')
  } finally {
    await page.close()
  }
})

test('saved labs animate the first frame and adjust packet speed as the pool catches up', async () => {
  const page = await browser.newPage()
  page.setDefaultTimeout(5000)
  try {
    const file = path.join(tmp, 'early-play.html')
    const html = fs.readFileSync(path.join(target, 'traffic.simulation.html'), 'utf8')
    const seed = {
      traffic: 1200,
      capacity: 1000,
      workers: 2,
      queued: 1200,
      seconds: 1,
      auto: 0,
      paused: true,
    }
    fs.writeFileSync(
      file,
      html
        .replace(/(id="seed">)[^<]+/, (_, prefix) => prefix + JSON.stringify(seed))
        .replace('</body>', '<script>document.getElementById("play").click()</script></body>'),
    )
    await page.goto(pathToFileURL(file).href)
    await page.waitForSelector('.packet', { state: 'attached' })
    const duration = () => page.locator('.packet animateMotion').last().getAttribute('dur')
    const busy = parseFloat(await duration())
    await page.locator('#time', { hasText: '00:03' }).waitFor()
    assert.ok(parseFloat(await duration()) > busy)
    assert.equal(await page.innerText('#rate'), '1,200')
  } finally {
    await page.close()
  }
})

test('the queue limit pauses playback and preserves the last valid exports', async () => {
  const page = await browser.newPage({ reducedMotion: 'reduce' })
  page.setDefaultTimeout(5000)
  try {
    await page.goto(pathToFileURL(path.join(target, 'traffic.simulation.html')).href)
    await page.waitForSelector('#diagram svg')
    await page.evaluate(() => {
      model.queued = 1000000000
      evaluate(0)
    })
    await page.locator('#queued', { hasText: '1,000,000,000' }).waitFor()
    await page.click('#step')
    await page.locator('#error', { hasText: 'queue limit' }).waitFor()
    assert.ok(await page.isEnabled('#snapshot'))
    assert.ok(await page.isEnabled('#save'))
    await page.click('[data-rate="1200"]')
    await page.click('#step')
    await page.locator('#queued', { hasText: '999,999,200' }).waitFor()
  } finally {
    await page.close()
  }
})
