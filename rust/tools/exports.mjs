// Exercise the release binary, including all of the optional export backends.
import { execFileSync } from 'node:child_process'
import { readFileSync, writeFileSync, mkdtempSync, rmSync } from 'node:fs'
import { fileURLToPath } from 'node:url'
import assert from 'node:assert/strict'
process.chdir(fileURLToPath(new URL('../..', import.meta.url)))
const cli = 'rust/target/release/sceno-rs'
const tmp = mkdtempSync('rust/target/export-')
const exec = (...args) => execFileSync(cli, args, { stdio: ['ignore', 'pipe', 'pipe'] })
try {
  const data = JSON.parse(readFileSync('rust/tests/contract.json'))
  const component = 'rust/examples/deploy-flow'
  const expanded = exec('expand', '-i', component + '.mr', '--data', component + '.input')
  assert.deepEqual(expanded, readFileSync(component + '.kdl'))
  let count = 0
  for (const [name, ref] of Object.entries(data)) {
    if (!ref.slides) continue
    const base = tmp + '/deck' + ++count
    const file = ref.source ? base + '.kdl' : name
    if (ref.source) writeFileSync(file, ref.source)
    const validate = JSON.parse(exec('validate', '-i', file, '--json'))
    assert.ok(validate.ok, name)
    exec('render', '-i', file, '--all', '-o', base)
    const pdf = readFileSync(base + '.pdf', 'latin1')
    assert.ok(pdf.startsWith('%PDF-'), name)
    assert.equal(pdf.match(/\/Type\s*\/Page\b/g)?.length, ref.slides.length, name)
    for (const [suffix, expected] of [
      ['.html', 1],
      ['.slides.html', ref.slides.length],
    ]) {
      const html = readFileSync(base + suffix, 'utf8')
      assert.equal(html.match(/<section>/g)?.length, expected, name)
    }
    for (const [i, slide] of ref.slides.entries()) {
      const stem = base + (ref.slides.length === 1 ? '' : '-' + (i + 1))
      const svg = readFileSync(stem + '.svg', 'utf8')
      assert.match(svg, /font-weight:600;src:url\(data:font\/woff2/)
      assert.equal(svg.match(/data-node=/g)?.length, Object.keys(slide.nodes).length, name)
      const png = readFileSync(stem + '.png')
      assert.equal(png.toString('hex', 0, 8), '89504e470d0a1a0a', name)
      const [, w, h] = svg.match(/<svg [^>]*width="([\d.]+)" height="([\d.]+)"/)
      assert.equal(png.readUInt32BE(16), Math.floor(2 * w), name)
      assert.equal(png.readUInt32BE(20), Math.floor(2 * h), name)
    }
  }
  console.log('Checked all exports on ' + count + ' diagrams and the Morrow example.')
} finally {
  rmSync(tmp, { recursive: true, force: true })
}
