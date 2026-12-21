// Exercise the release binary, including all of the optional export backends.
import { execFileSync } from 'node:child_process'
import { readFileSync, readdirSync, writeFileSync, mkdtempSync, rmSync } from 'node:fs'
import { target, rustBin as cli } from './reference.mjs'
import assert from 'node:assert/strict'
const tmp = mkdtempSync(target + '/export-')
const exec = (...args) => execFileSync(cli, args, { stdio: ['ignore', 'pipe', 'pipe'] })
try {
  const data = JSON.parse(readFileSync('rust/tests/contract.json'))
  const component = 'rust/examples/deploy-flow'
  const expanded = exec('expand', '-i', component + '.mr', '--data', component + '.input')
  assert.deepEqual(expanded, readFileSync(component + '.kdl'))
  const deployment = JSON.parse(exec('validate', '-i', component + '.kdl', '--compact'))
  assert.ok(deployment.ok)
  assert.equal(deployment.slides.length, 1)
  assert.equal(deployment.slides[0].nodes.length, 7)
  assert.equal(deployment.slides[0].edges.length, 6)
  const frozen = Object.entries(data).filter(([, ref]) => ref.slides)
  const released = Object.entries(JSON.parse(readFileSync('rust/tests/v0.5.4.json')))
  // Check new or changed KDL separately from the immutable Go inputs.
  const current = []
  for (const root of ['examples', 'rust/handbook/templates', 'rust/examples', 'website/scenes']) {
    for (const file of readdirSync(root, {recursive: true}).filter((f) => f.endsWith('.kdl'))) {
      const name = root + '/' + file
      const source = readFileSync(name, 'utf8')
      if (data[name]?.source === source) continue
      const report = JSON.parse(exec('validate', '-i', name, '--compact'))
      assert.ok(report.ok, name)
      current.push([name, { source, slides: report.slides }])
    }
  }
  for (const [name, ref] of [...frozen, ...released, ...current]) {
    const dir = mkdtempSync(tmp + '/case-')
    const base = dir + '/drawing'
    const file = dir + '/input.kdl'
    writeFileSync(file, ref.source)
    const validate = JSON.parse(exec('validate', '-i', file, '--json'))
    assert.ok(validate.ok, name)
    exec('render', '-i', file, '--all', '-o', base)
    if (ref.files) {
      const files = readdirSync(dir)
        .filter((f) => f !== 'input.kdl')
        .sort()
      assert.deepEqual(files, ref.files, name)
    }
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
      assert.match(svg, /font-weight:600;src:url\(data:font\/ttf/)
      assert.equal(svg.match(/data-node=/g)?.length, Object.keys(slide.nodes).length, name)
      if (Array.isArray(slide.nodes)) {
        const ids = [...svg.matchAll(/data-node="([^"]+)"/g)].map((m) => m[1])
        assert.deepEqual(ids.sort(), slide.nodes.map((n) => n.id).sort(), name)
      }
      const png = readFileSync(stem + '.png')
      assert.equal(png.toString('hex', 0, 8), '89504e470d0a1a0a', name)
      const [, w, h] = svg.match(/<svg [^>]*width="([\d.]+)" height="([\d.]+)"/)
      assert.equal(png.readUInt32BE(16), Math.floor(2 * w), name)
      assert.equal(png.readUInt32BE(20), Math.floor(2 * h), name)
    }
    rmSync(dir, { recursive: true })
  }
  console.log(
    `Checked all exports on ${frozen.length} reference inputs, ${released.length} release inputs and ${current.length} additional examples.`,
  )
} finally {
  rmSync(tmp, { recursive: true, force: true })
}
