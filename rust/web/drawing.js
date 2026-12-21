// Import the renderer's drawing primitives only. Never insert source markup as HTML.
function drawing(text) {
  const doc = new DOMParser().parseFromString(text, 'image/svg+xml')
  const root = doc.documentElement
  const allowed = new Set(
    'svg defs marker path rect circle ellipse line polyline polygon g text tspan title desc clipPath filter feDropShadow feGaussianBlur feOffset feMerge feMergeNode linearGradient stop'.split(
      ' ',
    ),
  )
  if (root.localName !== 'svg') throw Error('The renderer produced an unreadable SVG.')
  for (const el of doc.querySelectorAll('*')) {
    if (el.namespaceURI !== 'http://www.w3.org/2000/svg' || !allowed.has(el.localName))
      throw Error('Unexpected SVG element ' + el.localName)
    for (const a of el.attributes) {
      if (
        /^on|^href$|^style$/i.test(a.localName) ||
        (/url\s*\(/i.test(a.value) && !/^url\(#[\w-]+\)$/.test(a.value) && a.name !== 'data-node')
      )
        throw Error('Unexpected SVG attribute ' + a.name)
    }
  }
  return document.importNode(root, true)
}
