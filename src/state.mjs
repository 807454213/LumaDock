// React may batch several IPC messages. Each patch must use the immediately
// preceding state, including when pins move into or out of a group.
export function mergeState(previous, patch, kind) {
  if (!previous || (kind === 'quick' && patch.quickOpen === false)) return patch
  if (!patch.items) return { ...previous, ...patch }
  const icons = new Map()
  for (const item of previous.items || []) {
    for (const entry of item.members || [item]) icons.set(entry.path, entry.icon)
  }
  function restore(item) {
    if (item.members) return { ...item, members: item.members.map(restore) }
    return 'icon' in item ? item : { ...item, icon: icons.get(item.path) }
  }
  return { ...previous, ...patch, items: patch.items.map(restore) }
}

// Both panel renderers commit synchronously. The first animation callback
// precedes paint, so wait for the following frame before exposing the window.
export function reportQuickPaint(patch, call) {
  const frame = patch.quickFrame
  if (!frame) return
  requestAnimationFrame(() => requestAnimationFrame(() => call('quick-painted', frame)))
}
