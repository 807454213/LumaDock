// Sample a tiny BGRA bitmap once per song. Saturated midtones carry more
// weight than a white border or a dark backdrop. Keep the brightest hue
// readable against the island even for very dark covers.
function albumTint(pixels) {
  const bins = Array.from({ length: 12 }, () => [0, 0, 0, 0])
  for (let i = 0; i < pixels.length; i += 4) {
    if (pixels[i + 3] < 210) continue
    const r = pixels[i + 2], g = pixels[i + 1], b = pixels[i]
    const high = Math.max(r, g, b), low = Math.min(r, g, b)
    const range = high - low
    if (range < 25 || high < 48) continue
    const hue = high === r ? (g - b) / range : high === g ? 2 + (b - r) / range : 4 + (r - g) / range
    const bin = bins[(Math.round(hue * 2) + 12) % 12]
    const weight = range * (1 - Math.abs(high + low - 255) / 510)
    bin[0] += weight
    bin[1] += r * weight
    bin[2] += g * weight
    bin[3] += b * weight
  }
  const [weight, ...rgb] = bins.reduce((a, b) => b[0] > a[0] ? b : a)
  if (!weight) return null
  const min = Math.min(...rgb), span = Math.max(...rgb) - min
  if (!span) return null
  return '#' + rgb.map(value => Math.round(131 + (value - min) * 124 / span).toString(16)).join('')
}

function thumbnail(nativeImage, cover) {
  if (!cover?.startsWith('data:image/png;base64,')) return null
  const image = nativeImage.createFromDataURL(cover)
  if (image.isEmpty()) return null
  const { width, height } = image.getSize()
  const side = Math.min(width, height)
  const crop = image.crop({ x: (width - side) >> 1, y: (height - side) >> 1, width: side, height: side })
  const tile = crop.resize({ width: 48, height: 48 })
  return { url: tile.toDataURL(), tint: albumTint(tile.toBitmap()) }
}

module.exports = { albumTint, thumbnail }
