// Some players publish a blank title between tracks. Retain only the last
// media identity while still advancing volume, brightness and other readings.
export function rememberClock(before, next) {
  if (next.title?.trim()) return next
  return { ...next, title: before?.title, artist: before?.artist }
}

// Compare already-published snapshots. A first read, a reconnect, a progress tick
// or a change in the current window must not interrupt the clock.
export function clockChange(before, next) {
  if (!before) return null
  const changed = key => Number.isFinite(before[key]) && Number.isFinite(next[key]) && before[key] !== next[key]
  const switched = key => typeof before[key] === 'boolean' && typeof next[key] === 'boolean' && before[key] !== next[key]
  if (switched('muted') || changed('volume')) {
    return next.muted ? { kind: 'mute', text: '输出已静音' }
      : { kind: 'volume', text: '音量', level: next.volume }
  }
  if (changed('brightness')) return { kind: 'brightness', text: '亮度', level: next.brightness }
  if (changed('shelfCount') && next.shelfCount > before.shelfCount) {
    return { kind: 'shelf', text: '已暂存 ' + (next.shelfCount - before.shelfCount) + ' 项' }
  }
  if (switched('charging')) return { kind: 'battery', text: next.charging ? '已接入电源' : '正在使用电池' }
  if (next.playing && next.title?.trim() && before.title && (next.title !== before.title || next.artist !== before.artist)) {
    return { kind: 'music', text: [next.title, next.artist].filter(Boolean).join(' · ') }
  }
  return null
}
