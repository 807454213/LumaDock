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

export function liveActivities({ media, mediaEnabled, deadline, updateProgress, now }) {
  const activities = []
  const title = media?.title?.trim()
  if (mediaEnabled && media?.source && title && media.status !== 'Stopped' &&
      (media.playing || media.status === 'Paused' || media.play)) {
    activities.push({ kind: 'music', text: title, description: [title, media.artist].filter(Boolean).join(' · ') })
  }
  const left = deadline - now
  if (Number.isFinite(left) && left > 0) {
    const remaining = left < 60000 ? Math.ceil(left / 1000) + '秒' : Math.ceil(left / 60000) + '分'
    activities.push({ kind: 'power', text: '关机 ' + remaining })
  }
  if (Number.isFinite(updateProgress?.percent)) {
    const level = Math.max(0, Math.min(100, Math.floor(updateProgress.percent)))
    activities.push({ kind: 'update', text: '更新', level, description: updateProgress.label + ' ' + level + '%' })
  }
  return activities
}

export function clockContent({ activities, notice, moving, dropping, detail }) {
  if (moving) return { kind: 'idle', badges: [] }
  if (dropping) return { kind: 'drop', text: '松手暂存', badges: [] }
  const current = notice || activities[0]
  if (!current) return { kind: detail ? 'date' : 'idle', badges: [] }
  return { ...current, badges: notice ? [] : activities.slice(1) }
}

export const panelFor = {
  music: 'media', power: 'power', update: 'update', shelf: 'shelf', folders: 'folders',
  volume: 'volume', mute: 'volume', brightness: 'brightness', battery: 'battery',
}

// A stable visual signature for a song, not a microphone or loopback capture.
// Playback ticks and pause/resume leave the shape and phase unchanged.
export function trackStyle(source, title, artist, album) {
  const key = JSON.stringify([source, title, artist, album])
  let hash = 2166136261
  for (let i = 0; i < key.length; i++) hash = Math.imul(hash ^ key.charCodeAt(i), 16777619) >>> 0
  const colors = ['#ff9dba', '#8ce4dd', '#c6aeff', '#ffc389', '#91ccff', '#b8e989']
  const tint = colors[hash % colors.length]
  const bars = [6, 11, 15, 12, 16, 11, 7].map((peak, i) => {
    const seed = (hash >>> (4 * i)) & 255
    return { height: peak - seed % 4, animationDuration: (460 + seed * 2) + 'ms',
      animationDelay: -(i * 91 + seed) + 'ms' }
  })
  return { key, tint, bars }
}
