async function initialize() {
  const packed = '@WASM@'
  const compressed = Uint8Array.fromBase64
    ? Uint8Array.fromBase64(packed)
    : Uint8Array.from(atob(packed), (c) => c.charCodeAt(0))
  const stream = new Response(compressed).body.pipeThrough(new DecompressionStream('gzip'))
  const module = await new Response(stream).arrayBuffer()
  wasm_bindgen.initSync({ module })
}
const initialized = initialize()
self.onmessage = async ({ data: { id, source, script, input, simulation, repair } }) => {
  try {
    await initialized
    if (repair) {
      const repaired = wasm_bindgen.apply_repair(source, JSON.stringify(repair))
      self.postMessage({ id, repaired })
    } else if (script !== undefined) {
      const generated = wasm_bindgen.expand_component(script, input)
      const [report, svgs] = JSON.parse(wasm_bindgen.evaluate_kdl(generated))
      if (!report.ok) throw Error(report.errors.map((e) => e.message).join('\n') || 'Empty diagram')
      self.postMessage({ id, generated, svg: simulation ? svgs[0] : undefined })
    } else {
      const [report, svgs] = JSON.parse(wasm_bindgen.evaluate_kdl(source))
      self.postMessage({ id, report, svgs })
    }
  } catch (error) {
    self.postMessage({ id, error: String(error) })
  }
}
