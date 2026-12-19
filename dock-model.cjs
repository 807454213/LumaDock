const path = require('node:path').win32
const { randomUUID } = require('node:crypto')

// Keep the original launchers flat on disk, including shortcut targets and arguments.
function blocks(pins) {
  const groups = new Map()
  for (const pin of pins) {
    const id = /^group:[a-f0-9-]{36}$/.test(pin.groupId) ? pin.groupId : pin.path
    if (!groups.has(id)) groups.set(id, [])
    groups.get(id).push(pin)
  }
  return [...groups.values()]
}

function ungroup(pin) {
  const { groupId, groupName, ...rest } = pin
  return rest
}

function normalize(pins) {
  return blocks(pins).flatMap(group => group.length === 1 ? ungroup(group[0]) : group)
}

function dockItems(launchers) {
  return blocks(launchers).map(members => {
    const first = members[0]
    if (members.length === 1) return first
    return { path: first.groupId, name: first.groupName || '应用分组', pinned: true,
      members, wins: members.flatMap(member => member.wins) }
  })
}

function editPins(pins, { action, source, target, name }) {
  const rows = blocks(pins)
  const find = key => rows.findIndex(group => (group[0].groupId || group[0].path) === key)
  const to = find(target)
  if (to < 0) return pins
  const group = rows[to]
  if (action === 'move' || action === 'combine') {
    const from = find(source)
    if (from < 0 || from === to) return pins
    if (action === 'move') rows.splice(to, 0, ...rows.splice(from, 1))
    else {
      if (rows[from].length !== 1) return pins
      const groupId = group[0].groupId || 'group:' + randomUUID()
      const groupName = group[0].groupName || '应用分组'
      rows[to] = [...group, rows[from][0]].map(p => ({ ...p, groupId, groupName }))
      rows.splice(from, 1)
    }
  } else if (group.length < 2) return pins
  else if (action === 'rename' && typeof name === 'string' && name.trim()) {
    rows[to] = group.map(p => ({ ...p, groupName: name.trim().slice(0, 32) }))
  } else if (action === 'dissolve') rows[to] = group.map(ungroup)
  else if (action === 'extract' && group.some(p => p.path === source)) {
    rows[to] = group.filter(p => p.path !== source)
    rows.splice(to + 1, 0, [ungroup(group.find(p => p.path === source))])
  } else return pins
  return normalize(rows.flat())
}

const SHELF_LIMIT = 200

function mergePaths(existing, additions, limit = Infinity) {
  const unique = new Map()
  for (const paths of [existing, additions]) {
    for (const value of paths) {
      if (typeof value !== 'string' || !path.isAbsolute(value) || value.includes('\0')) continue
      const normalized = path.normalize(value)
      const key = normalized.replace(/[\\/]+$/, '').toLowerCase()
      if (!unique.has(key)) unique.set(key, normalized)
      if (unique.size >= limit) return [...unique.values()]
    }
  }
  return [...unique.values()]
}

// Explorer and the shelf both send real filesystem paths. Limit concurrent
// lookups (including network shares), but keep the user's drop order.
async function droppedFolders(paths, stat) {
  const unique = mergePaths([], paths)
  const folders = []
  for (let i = 0; i < unique.length; i += 8) {
    const batch = await Promise.all(unique.slice(i, i + 8).map(async file => {
      try { if ((await stat(file)).isDirectory()) return file } catch { /* inaccessible */ }
    }))
    folders.push(...batch.filter(Boolean))
  }
  return folders
}

async function dragPaths(shelf, requested, access) {
  const selected = new Set(requested)
  const paths = shelf.filter(file => selected.has(file))
  if (!paths.length) return []
  // Checks start together and share one deadline. An offline share must not
  // hold up the other items beyond the user's drag gesture.
  let timer
  const deadline = new Promise(resolve => { timer = setTimeout(resolve, 400, null) })
  async function check(file) {
    try { await access(file); return file } catch { return null }
  }
  try {
    const checked = await Promise.all(paths.map(file => Promise.race([check(file), deadline])))
    return checked.filter(Boolean)
  } finally {
    clearTimeout(timer)
  }
}

function migrateBar(layout) {
  if (!Array.isArray(layout?.left) || !Array.isArray(layout.right) || !Array.isArray(layout.hidden)) return
  const keys = [...layout.left, ...layout.right]
  if (!keys.includes('folders')) layout.left.push('folders')
  if (!keys.includes('shelf')) {
    const side = layout.left.includes('folders') ? layout.left : layout.right
    side.splice(side.indexOf('folders') + 1, 0, 'shelf')
  }
  // Keep the user's previous opt-in, but never reserve a slot for the
  // retired player or let its free position invalidate the whole layout.
  const music = keys.includes('media') && !layout.hidden.includes('media')
  for (const side of ['left', 'right', 'hidden']) layout[side] = layout[side].filter(id => id !== 'media')
  if (layout.positions && typeof layout.positions === 'object') delete layout.positions.media
  return music
}

module.exports = { normalize, dockItems, editPins, mergePaths, migrateBar, SHELF_LIMIT, dragPaths, droppedFolders }
