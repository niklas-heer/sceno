// Reconstruct the migration baseline from the shipped executable and tag.
// No working-tree examples, templates or Go code participate in this capture.
import assert from 'node:assert/strict'
import { execFileSync } from 'node:child_process'
import { mkdtempSync, readFileSync, readdirSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'

const [binary, mode] = process.argv.slice(2)
assert.ok(
  binary && (!mode || mode === '--record'),
  'Run node rust/tools/released.mjs /path/to/sceno-0.5.4 [--record]',
)
const exe = resolve(binary)
process.chdir(fileURLToPath(new URL('../..', import.meta.url)))
const tag = 'v0.5.4'
const fixture = 'rust/tests/v0.5.4.json'
const run = (bin, ...args) => execFileSync(bin, args, { encoding: 'utf8', maxBuffer: 32 * 1024 * 1024 })
const git = (...args) => run('git', ...args)
const report = (...args) => JSON.parse(run(exe, ...args, '--json'))
const version = report('version')
assert.equal(version.version, tag.slice(1))
assert.equal(version.commit, 'b610868')
assert.equal(git('rev-parse', tag + '^{commit}').slice(0, 7), version.commit)
const sources = new Map()
for (const name of git('ls-tree', '-r', '--name-only', tag).trim().split('\n')) {
  if (name.endsWith('.kdl')) sources.set(name, git('show', tag + ':' + name))
}
const readme = git('show', tag + ':README.md')
let n = 0
for (const match of readme.matchAll(/\x60{3}kdl\n([\s\S]*?)\n\x60{3}/g))
  sources.set('README.md#' + ++n, match[1])
const guide = report('docs', 'guide')
for (const key of ['spec_minimal', 'spec_slides']) sources.set('docs guide#' + key, guide[key])

function scene({ title, subtitle, nodes, edges }) {
  return {
    title,
    subtitle,
    nodes: nodes
      .map(({ id, kind, label, icon, subtitle, fill, bounds: { x, y, w, h } }) => ({
        id,
        kind,
        label,
        icon,
        subtitle,
        fill,
        bounds: [x, y, w, h],
      }))
      .sort((a, b) => (a.id < b.id ? -1 : a.id > b.id ? 1 : 0)),
    edges: (edges ?? []).map(({ from, to, label }) => ({ from, to, label })),
  }
}

const cases = {}
for (const [name, source] of sources) {
  const dir = mkdtempSync(join(tmpdir(), 'sceno-release-'))
  try {
    const file = join(dir, 'input.kdl')
    writeFileSync(file, source)
    const validation = report('validate', '-i', file)
    assert.ok(validation.ok && validation.agent.render_ready, name)
    const advice = report('advise', '-i', file)
    const description = report('describe', '-i', file)
    assert.ok(advice.validation_ok && description.validation_ok && description.render_ready, name)
    run(exe, 'render', '-i', file, '--all', '-o', join(dir, 'drawing'))
    const files = readdirSync(dir)
      .filter((f) => f !== 'input.kdl')
      .sort()
    cases[name] = { source, score: advice.visual_score, slides: description.slides.map(scene), files }
  } finally {
    rmSync(dir, { recursive: true, force: true })
  }
}
if (mode === '--record') writeFileSync(fixture, JSON.stringify(cases, null, 2) + '\n')
else assert.deepEqual(JSON.parse(JSON.stringify(cases)), JSON.parse(readFileSync(fixture)))
console.log(`${sources.size} inputs verified against Sceno ${tag} (${version.commit})`)
