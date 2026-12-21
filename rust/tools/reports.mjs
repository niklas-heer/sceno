// The compact Studio fixtures exercise the drawing. Check the public CLI
// separately, including every field consumed by tools parsing --json.
import assert from 'node:assert/strict'
import { spawnSync } from 'node:child_process'
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { fileURLToPath } from 'node:url'

process.chdir(fileURLToPath(new URL('../..', import.meta.url)))
const corpus = JSON.parse(readFileSync('rust/tests/contract.json'))
const shipped = JSON.parse(readFileSync('rust/tests/v0.5.4.json'))
const tmp = mkdtempSync('rust/target/reports-')
function run(bin, command, file) {
  const result = spawnSync(bin, [command, '-i', file, '--json'], {
    maxBuffer: 32 * 1024 * 1024,
    encoding: 'utf8',
  })
  if (result.error) throw result.error
  assert.ok([0, 1, 2].includes(result.status), result.stderr)
  const data = result.stdout ? JSON.parse(result.stdout) : null
  return { status: result.status, data }
}
function compare(go, rust, path) {
  if (typeof go === 'number' && typeof rust === 'number') {
    assert.ok(Math.abs(go - rust) < 1e-6, `${path} expected ${go}, got ${rust}`)
  } else if (go && typeof go === 'object') {
    assert.ok(rust && typeof rust === 'object', `Missing ${path}`)
    assert.equal(Array.isArray(go), Array.isArray(rust), path)
    if (Array.isArray(go)) assert.equal(go.length, rust.length, path)
    for (const [k, v] of Object.entries(go)) compare(v, rust[k], `${path}.${k}`)
    // Rust can locate KDL lines that the old CLI left unspecified.
    for (const key of Object.keys(rust)) {
      if (!(key in go)) {
        assert.equal(key, 'line', `Unexpected ${path}.${key}`)
        assert.ok(Number.isInteger(rust.line) && rust.line > 0, path)
      }
    }
  } else assert.equal(rust, go, path)
}
try {
  let checks = 0
  // Some files have changed since the last Go release, including every starter.
  // Run both revisions through the in-tree Go reference, even if names coincide.
  const cases = [
    ...Object.entries(corpus),
    ...Object.entries(shipped).map(([name, fixture]) => ['v0.5.4/' + name, fixture]),
  ]
  for (const [name, fixture] of cases) {
    const file = fixture.source ? tmp + '/input.kdl' : name
    if (fixture.source) writeFileSync(file, fixture.source)
    for (const command of ['validate', 'advise', 'describe']) {
      const go = run('./output/sceno-go', command, file)
      const rust = run('./rust/target/release/sceno', command, file)
      compare(go, rust, command + ' ' + name)
      checks++
    }
  }
  console.log(`Matched ${checks} public CLI reports and exit codes`)
} finally {
  rmSync(tmp, { recursive: true, force: true })
}
