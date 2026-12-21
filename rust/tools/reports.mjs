// The compact Studio fixtures exercise the drawing. Check the public CLI
// separately, including every field consumed by tools parsing --json.
//
//   node rust/tools/reports.mjs                   Rust against the frozen Go reports
//   node rust/tools/reports.mjs --check [GO_BIN]  Check the frozen reports still cover
//                                                 the current inputs; with a legacy Go
//                                                 binary, also recapture and compare
//   node rust/tools/reports.mjs --record GO_BIN   Freeze reports from a legacy Go binary
//
// The Go reports were frozen from the last pre-cutover Go build. Recording
// refuses the Rust engine, so expectations can never be refreshed from Rust.
import assert from 'node:assert/strict'
import { spawnSync, execFileSync } from 'node:child_process'
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import {
  commands,
  target,
  canonical,
  checkContract,
  contractPath,
  geometryDigest,
  loadReference,
  referencePath,
  reportCases,
  rustBin,
  saveReference,
  sha256,
  verifyReference,
  VERSION,
} from './reference.mjs'

mkdirSync(target, { recursive: true })
const tmp = mkdtempSync(target + '/reports-')
// Reports carry the executable's own version, which is build metadata. The
// in-tree Go reference used to share the Rust version, so compare a placeholder.
const versions = new Map()
function buildVersion(bin) {
  if (!versions.has(bin))
    versions.set(bin, JSON.parse(execFileSync(bin, ['version', '--json'], { encoding: 'utf8' })).version)
  return versions.get(bin)
}
function unstamp(report, version) {
  if (report?.agent?.version === version) report.agent.version = VERSION
  if (report?.version === version) report.version = VERSION
  return report
}
function run(bin, command, file) {
  const result = spawnSync(bin, [command, '-i', file, '--json'], {
    maxBuffer: 32 * 1024 * 1024,
    encoding: 'utf8',
  })
  if (result.error) throw result.error
  assert.ok([0, 1, 2].includes(result.status), result.stderr)
  const report = result.stdout
    ? unstamp(canonical(JSON.parse(result.stdout), file), buildVersion(bin))
    : null
  return { exit: result.status, report }
}
function capture(bin, cases) {
  const out = {}
  for (const [i, [name, source]] of cases.entries()) {
    const file = `${tmp}/${i}/input.kdl`
    mkdirSync(`${tmp}/${i}`)
    writeFileSync(file, source)
    out[name] = { source }
    for (const command of commands) out[name][command] = run(bin, command, file)
  }
  return out
}
// Only this piece of copy named a retired implementation detail. Pin both
// strings and the field so a change elsewhere still fails the comparison.
function reviewedReport(command, expected) {
  if (command === 'describe' && expected.report?.agent?.hint ===
      'Uses pipeline.BuildAndEvaluate — same geometry and scene engine as validate and render.') {
    expected.report.agent.hint = 'Describe uses the same geometry and scene engine as validate and render.'
  }
  return expected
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
function goVersion(bin) {
  const version = JSON.parse(execFileSync(bin, ['version', '--json'], { encoding: 'utf8' }))
  assert.ok(!('engine' in version), `${bin} is not a Go build of Sceno: ${JSON.stringify(version)}`)
  return { ...version, sha256: sha256(readFileSync(bin)) }
}
const [mode, bin] = process.argv.slice(2)
try {
  if (mode === '--record') {
    assert.ok(bin, 'Run node rust/tools/reports.mjs --record /path/to/sceno-go')
    const generator = goVersion(bin)
    const cases = capture(bin, reportCases())
    const contract = checkContract(cases)
    const digest = geometryDigest(contract)
    // Without geometry.go nothing can re-derive the drawing fields, so a
    // re-record keeps the digest taken when they were last produced by Go.
    if (existsSync(referencePath))
      assert.equal(
        digest,
        loadReference().contract_geometry_sha256,
        `${contractPath} drawing fields changed since the Go capture`,
      )
    saveReference({ format: 1, generator, contract_geometry_sha256: digest, cases })
    console.log(`Froze ${Object.keys(cases).length} inputs from Sceno ${generator.version} (${generator.commit})`)
  } else if (mode === '--check') {
    const reference = verifyReference()
    const expected = reportCases()
    const checks = Object.keys(reference.cases).length * commands.length
    if (bin) {
      // Rebuilding the same sources can change the timestamp and executable hash.
      goVersion(bin)
      assert.deepEqual(capture(bin, expected), reference.cases, `${bin} no longer reproduces ${referencePath}`)
      console.log(`Recaptured ${checks} Go reports from ${bin}`)
    }
  } else {
    assert.ok(!mode, `Unknown option ${mode}`)
    const reference = loadReference()
    const cases = Object.entries(reference.cases)
    let checks = 0
    for (const [i, [name, ref]] of cases.entries()) {
      const file = `${tmp}/${i}/input.kdl`
      mkdirSync(`${tmp}/${i}`)
      writeFileSync(file, ref.source)
      for (const command of commands) {
        const rust = run(rustBin, command, file)
        compare(reviewedReport(command, ref[command]), rust, command + ' ' + name)
        checks++
      }
    }
    console.log(`Matched ${checks} public CLI reports and exit codes`)
  }
} finally {
  rmSync(tmp, { recursive: true, force: true })
}
