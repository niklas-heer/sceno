// Shared access to the frozen Go reference. Rust became the default in v0.6.0.
// Its CLI reports were captured once from the last pre-cutover Go build and are
// stored in rust/tests/go-reports.json.br. Nothing here runs Go or rewrites
// expectations from the Rust engine.
import assert from 'node:assert/strict'
import { createHash } from 'node:crypto'
import { readFileSync, writeFileSync } from 'node:fs'
import { resolve } from 'node:path'
import { fileURLToPath } from 'node:url'
import { brotliCompressSync, brotliDecompressSync, constants } from 'node:zlib'

process.chdir(fileURLToPath(new URL('../..', import.meta.url)))

export const target = resolve(process.env.CARGO_TARGET_DIR || 'rust/target')
export const rustBin = target + '/release/sceno'
export const contractPath = 'rust/tests/contract.json'
export const releasedPath = 'rust/tests/v0.5.4.json'
export const referencePath = 'rust/tests/go-reports.json.br'
export const commands = ['validate', 'advise', 'describe']
// Paths appear in reports (`input`, suggested commands). Both engines read
// the same source from different temporary paths, so compare a placeholder.
export const INPUT = '<input>'
export const VERSION = '<version>'

export const readJson = (file) => JSON.parse(readFileSync(file, 'utf8'))
export const sha256 = (data) => createHash('sha256').update(data).digest('hex')

// The retired engine cannot interpret newer KDL features. Keep the historical
// cases fixed. scripts/verify-corpus.sh checks all current examples separately.
export function corpusFiles() {
  return Object.entries(readJson(contractPath))
    .filter(([name]) => name.endsWith('.kdl'))
    .map(([name]) => name)
}

// Report cases in a stable order: the contract corpus, then the v0.5.4 inputs.
export function reportCases() {
  const contract = readJson(contractPath)
  const released = readJson(releasedPath)
  return [
    ...Object.entries(contract).map(([name, entry]) => [name, entry.source]),
    ...Object.entries(released).map(([name, entry]) => ['v0.5.4/' + name, entry.source]),
  ]
}

export function canonical(value, input) {
  if (typeof value === 'string') return value.replaceAll(input, INPUT)
  if (Array.isArray(value)) return value.map((v) => canonical(v, input))
  if (value && typeof value === 'object')
    return Object.fromEntries(Object.entries(value).map(([k, v]) => [k, canonical(v, input)]))
  return value
}

export function loadReference() {
  const data = JSON.parse(brotliDecompressSync(readFileSync(referencePath)).toString('utf8'))
  assert.equal(data.format, 1, referencePath)
  return data
}

export function saveReference(data) {
  const text = JSON.stringify(data)
  writeFileSync(
    referencePath,
    brotliCompressSync(text, {
      params: {
        [constants.BROTLI_PARAM_QUALITY]: 11,
        [constants.BROTLI_PARAM_LGWIN]: 24,
        [constants.BROTLI_PARAM_SIZE_HINT]: text.length,
      },
    }),
  )
}

// Preserve subpixel positions without recording floating-point roundoff.
const precision = (_, v) => (typeof v === 'number' ? Math.round(v * 1e6) / 1e6 : v)

// The contract fields that compare.mjs used to read from the Go CLI. The
// others (canvas, text, routes, interiors) came from Go SVG output and
// geometry.go and are covered by geometryDigest instead.
export function cliFields(source, validate, advise, describe) {
  const issues = (arr) =>
    (arr ?? []).map((i) => [
      i.code,
      i.slide_index || 0,
      ...(i.repairs ?? []).map((r) => [r.target, r.properties]),
    ])
  const v = validate.report
  const entry = {
    source,
    ok: v.ok,
    exit: validate.exit,
    errors: issues(v.errors),
    warnings: issues(v.warnings),
  }
  if (v.ok) {
    entry.score = advise.report.visual_score ?? null
    entry.slides = describe.report.slides.map((s) => ({
      nodes: Object.fromEntries(
        s.nodes.map((n) => {
          const { x, y, w, h } = n.bounds ?? n.rect
          return [n.id, [n.kind, n.label.replaceAll('\n', ' / '), x, y, w, h]]
        }),
      ),
      edges: (s.edges ?? []).map((e) => [e.from, e.to, e.label ?? '']),
    }))
  }
  return JSON.parse(JSON.stringify(entry, precision))
}

export function contractCliFields(entry) {
  const { slides, ...rest } = entry
  if (!slides) return rest
  return { ...rest, slides: slides.map(({ nodes, edges }) => ({ nodes, edges })) }
}

export function geometryDigest(contract) {
  const geometry = Object.entries(contract).map(([name, entry]) => [
    name,
    (entry.slides ?? []).map(({ canvas, text, routes, interiors }) => ({
      canvas,
      text,
      routes,
      interiors,
    })),
  ])
  return sha256(JSON.stringify(geometry))
}
// The contract fields derived from Go reports must agree with those reports.
export function checkContract(cases) {
  const contract = readJson(contractPath)
  for (const [name, entry] of Object.entries(contract)) {
    const ref = cases[name]
    assert.ok(ref, `${name} has no frozen Go report`)
    const derived = cliFields(ref.source, ref.validate, ref.advise, ref.describe)
    assert.deepEqual(contractCliFields(entry), derived, `${contractPath}: ${name}`)
  }
  return contract
}

// Checks that need no Go: the frozen reports cover exactly the current
// contract and release inputs. The contract still holds the original geometry.
export function verifyReference() {
  const reference = loadReference()
  assert.deepEqual(
    Object.entries(reference.cases).map(([name, { source }]) => [name, source]),
    reportCases(),
    `${referencePath} no longer matches ${contractPath} or ${releasedPath}`,
  )
  const contract = readJson(contractPath)
  const files = corpusFiles()
  assert.equal(files.length, 21, 'Expected all 21 historical repository inputs')
  assert.equal(Object.keys(contract).length, 31, 'Expected all 31 Go contract cases')
  assert.equal(Object.keys(reference.cases).length, 58, 'Expected all 58 Go report inputs')
  checkContract(reference.cases)
  assert.equal(
    geometryDigest(contract),
    reference.contract_geometry_sha256,
    `${contractPath} canvas, text, routes or interiors differ from the frozen Go capture`,
  )
  const { commit } = reference.generator
  console.log(
    `Frozen Go reference at commit ${commit} covers ${files.length} repository files, ` +
      `${Object.keys(contract).length} contract cases and ${Object.keys(reference.cases).length * commands.length} reports`,
  )
  return reference
}
