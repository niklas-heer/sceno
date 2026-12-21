import { readFileSync, writeFileSync, mkdirSync } from 'node:fs'
import { gzipSync } from 'node:zlib'
import { execFileSync } from 'node:child_process'
import { fileURLToPath } from 'node:url'
process.chdir(fileURLToPath(new URL('../', import.meta.url)))
const read = (path) => readFileSync(path, 'utf8').trimEnd()
const b64 = (path) => readFileSync(path, 'base64')
const run = (bin, args) => execFileSync(bin, args, { stdio: 'inherit' })
const dir = 'target/web'
mkdirSync(dir, { recursive: true })
if (!process.argv.includes('--bundle-only')) {
  run('cargo', [
    'rustc',
    '--crate-type=cdylib',
    '--lib',
    '--profile',
    'studio',
    '--locked',
    '--no-default-features',
    '--target',
    'wasm32-unknown-unknown',
    '--features',
    'morrow',
  ])
  run(process.env.WASM_BINDGEN || 'wasm-bindgen', [
    '--target',
    'no-modules',
    '--remove-name-section',
    '--remove-producers-section',
    '--out-dir',
    dir,
    '--out-name',
    'engine',
    'target/wasm32-unknown-unknown/studio/sceno_rs.wasm',
  ])
}
const assets = '../website/public/'
const fonts = ['Regular', 'Medium', 'SemiBold', 'Bold']
  .map(
    (face, i) =>
      `@font-face{font-family:Inter;font-weight:${[400, 500, 600, 700][i]};src:url(data:font/woff2;base64,${b64('assets/fonts/Inter-' + face + '.woff2')})}`,
  )
  .join('')
const style =
  '/*' +
  read(assets + 'fonts/BigShoulders-OFL.txt') +
  '*/' +
  fonts +
  '@font-face{font-family:Stencil;src:url(data:font/woff2;base64,' +
  b64(assets + 'fonts/BigShouldersStencil.woff2') +
  ')}' +
  read('web/style.css')
const templates = {
  ...Object.fromEntries(
    ['services', 'approval', 'events'].map((name) => [
      name + '.kdl',
      read('../website/scenes/' + name + '.kdl'),
    ]),
  ),
  'illustrated.kdl': read('examples/illustrated.kdl'),
  'worker-outage.kdl': read('examples/worker-outage.kdl'),
  'orders.kdl': read('examples/orders.kdl'),
  'relative-placement.kdl': read('../examples/relative-placement.kdl'),
  'request-flow.kdl': read('handbook/templates/request-flow.kdl'),
  'presentation.kdl': read('handbook/templates/presentation.kdl'),
  'slides-dark.kdl': read('../examples/slides-dark.kdl'),
}
const worker =
  read(dir + '/engine.js') +
  '\n' +
  read('web/worker.js').replace(
    '@WASM@',
    gzipSync(readFileSync(dir + '/engine_bg.wasm'), { level: 9 }).toString('base64'),
  )
function simulationPage(resources, fonts, embedded) {
  const config = JSON.stringify({ worker: resources.worker, script: resources.traffic, embedded }).replaceAll(
    '<',
    '\\u003c',
  )
  return resources.simulation.replace('@FONTS@', () => fonts).replace('@CONFIG@', () => config)
}
const simulation = read('web/simulation.html')
  .replaceAll('@ICON@', b64(assets + 'icon.svg'))
  .replace('@STYLE@', () => read('web/simulation.css'))
  .replace('@DRAWING@', () => read('web/drawing.js'))
  .replace('@SCRIPT@', () => read('web/simulation.js'))
  .replace('@SEED@', JSON.stringify({ traffic: 2400, capacity: 1000, workers: 2, queued: 0, auto: 0 }))
const resources = {
  simulation,
  traffic: read('examples/traffic.mr'),
  trafficInput: read('examples/traffic.input'),
  interLicense: read('assets/fonts/LICENSE.txt'),
  worker,
  templates,
  components: Object.fromEntries(
    ['deploy-flow', 'worker-outage'].map((name) => [
      name,
      { input: read('examples/' + name + '.input'), script: read('examples/' + name + '.mr') },
    ]),
  ),
  walkthrough: read('web/walkthrough.html'),
  deck: read('web/deck.html'),
}
writeFileSync(
  'target/traffic.simulation.html',
  simulationPage(resources, '/*' + resources.interLicense + '*/' + fonts, false),
)
const bundle = [
  "'use strict'",
  'const resources=' + JSON.stringify(resources).replaceAll('<', '\\u003c'),
  simulationPage.toString(),
  read('web/drawing.js'),
  read('web/placement.js'),
  read('web/gestures.js'),
  read('web/app.js'),
].join(';\n')
const html = read('web/index.html')
  .replaceAll('@ICON@', b64(assets + 'icon.svg'))
  .replace('@STYLE@', () => style)
  .replace('@BUNDLE@', () => bundle)
writeFileSync('target/sceno-studio.html', html)
console.log(
  'Built rust/target/sceno-studio.html (' + (Buffer.byteLength(html) / 1048576).toFixed(2) + ' MiB)',
)
