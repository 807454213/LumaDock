const { isDeepStrictEqual } = require('node:util')

// Snapshot mutable containers, but share immutable lists and image strings.
// Every window gets only the data its view uses.
function view(kind, s) {
  if (kind === 'quick' && !s.quickOpen) return { quickOpen: false }
  const prefs = { ...s.prefs }
  if (kind === 'dock') return { prefs, items: s.items, geo: s.geo, hidden: s.hidden }
  if (kind === 'finder') {
    const progress = s.updateInfo?.progress
    const data = {
      prefs, devices: { ...s.devices }, active: s.active, media: s.media, shelfCount: s.shelfPaths.length,
      deadline: s.deadline || 0, quickOpen: s.quickOpen, quickMode: s.quickOpen ? s.quickMode : undefined,
    }
    // Only the transfer stage reports byte counts. Do not forward speed samples,
    // release metadata or paused downloads to the bar.
    if (progress?.stats && Number.isFinite(progress.percent)) {
      data.updateProgress = { label: progress.label, percent: progress.percent }
    }
    return data
  }
  if (kind === 'settings') {
    const updateInfo = { ...s.updateInfo }
    if (updateInfo.available) updateInfo.available = { ...updateInfo.available }
    return { prefs, devices: { ...s.devices }, displays: s.displays(), updateInfo,
      loginRevision: s.loginRevision, updateFocus: s.updateFocus, activeFolderShortcut: s.activeFolderShortcut }
  }
  const mode = s.quickMode
  const data = { prefs, quickOpen: true, quickMode: mode, quickFrame: s.quickFrame, fromCenter: s.fromCenter }
  if (['controls', 'volume', 'brightness', 'battery', 'wifi', 'bluetooth'].includes(mode)) {
    data.devices = { ...s.devices }
  }
  if (['volume', 'brightness', 'battery'].includes(mode)) {
    const current = s.hardware[mode]
    data.hardware = { [mode]: current && { ...current } }
  }
  if (mode === 'volume') data.soundPage = s.soundPage
  if (mode === 'media') data.media = s.media
  if (mode === 'controls') data.hotspot = { ...s.hotspot }
  if (mode === 'folders') {
    data.activeFolderShortcut = s.activeFolderShortcut
    data.folderPaths = s.folderPaths
    if (s.folderPreview) {
      data.folderPreview = true
      // Retain the original shelf component only for the duration of its preview.
      if (s.folderPreview.shelfX != null) data.shelfPaths = s.shelfPaths
    }
  }
  if (mode === 'shelf') data.shelfPaths = s.shelfPaths
  if (mode === 'power') data.deadline = s.deadline
  if (mode === 'group') data.group = s.items.find(it => it.path === s.currentGroup)
  return data
}

// Title, order and preview changes should not resend even one unchanged PNG.
function withoutKnownIcons(items, previous) {
  const known = new Map()
  for (const item of previous) {
    for (const entry of item.members || [item]) known.set(entry.path, entry.icon)
  }
  function strip(item) {
    if (item.members) return { ...item, members: item.members.map(strip) }
    if (!item.icon || item.icon !== known.get(item.path)) return item
    const { icon, ...rest } = item
    return rest
  }
  return items.map(strip)
}

function createSender() {
  const last = new WeakMap()
  return function send(target, kind, state, ready = false) {
    // A new renderer subscribes before requesting its full initial snapshot.
    if (!ready && !last.has(target)) return
    const prev = ready ? undefined : last.get(target)
    const next = view(kind, state)
    let patch = next
    if (prev) {
      if (kind === 'quick' && !next.quickOpen) {
        if (!prev.quickOpen) return
      } else {
        patch = {}
        for (const key of Object.keys(prev)) if (!(key in next)) patch[key] = undefined
        for (const [key, value] of Object.entries(next)) {
          if (isDeepStrictEqual(prev[key], value)) continue
          patch[key] = key === 'items' ? withoutKnownIcons(value, prev.items) : value
        }
        if (!Object.keys(patch).length) return
      }
    }
    target.send('state', patch)
    last.set(target, next)
  }
}

module.exports = { createSender }
