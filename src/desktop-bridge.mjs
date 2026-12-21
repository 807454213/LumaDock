// WebView2 marshals File objects separately. Paths are resolved only by
// the native controller. The document cannot supply its own role or origin.
export function connectDesktop(page) {
  if (page.opener) page.opener = null
  const channel = page.chrome.webview
  const handlers = { state: new Set(), volume: new Set(), meter: new Set(), dragging: new Set() }
  const pending = new Map()
  let next = 1, frame = 0
  let currentItems, currentGroup

  function request(cmd, arg = null, files) {
    const seq = next++
    return new Promise((resolve, reject) => {
      const timeout = page.setTimeout(() => {
        pending.delete(seq)
        resolve(false)
      }, 125000)
      pending.set(seq, { resolve, reject, timeout })
      try {
        const message = JSON.stringify({ cmd, arg, seq, frame })
        if (files) channel.postMessageWithAdditionalObjects(message, files)
        else channel.postMessage(message)
      } catch (e) {
        page.clearTimeout(timeout)
        pending.delete(seq)
        reject(e)
      }
    })
  }

  function mergeIcons(data, icons, removed) {
    if (data.quickOpen === false || removed.includes('group')) currentGroup = undefined
    const patch = list => {
      const known = new Map()
      for (const it of currentItems || []) {
        for (const member of it.members || [it]) known.set(member.path, member.icon)
      }
      for (const member of currentGroup?.members || []) known.set(member.path, member.icon)
      const withIcon = item => {
        if (item.members) return { ...item, members: item.members.map(withIcon) }
        const icon = icons?.[item.path] || item.icon || known.get(item.path)
        return icon ? { ...item, icon } : item
      }
      return list.map(withIcon)
    }
    const changed = icons && Object.keys(icons).length > 0
    if (data.items || (currentItems && changed)) currentItems = data.items = patch(data.items || currentItems)
    if (data.group || (currentGroup && changed)) currentGroup = data.group = patch([data.group || currentGroup])[0]
  }

  channel.addEventListener('message', ({ data: msg }) => {
    if (msg.type === 'compose' && page.location.hash === '#dock') {
      const url = new URL(msg.url)
      if (url.origin === page.location.origin && url.pathname === page.location.pathname &&
          ['#quick', '#finder'].includes(url.hash)) page.open(url.href, '_blank')
      return
    }
    if (msg.type === 'reply') {
      const slot = pending.get(msg.seq)
      if (!slot) return
      pending.delete(msg.seq)
      page.clearTimeout(slot.timeout)
      if (msg.error) slot.reject(new Error(msg.error))
      else slot.resolve(msg.data)
      return
    }
    if (msg.type === 'state') {
      const removed = msg.unset || []
      for (const name of removed) msg.data[name] = undefined
      if (msg.data.quickFrame) frame = msg.data.quickFrame
      if (msg.data.quickOpen === false) frame = 0
      mergeIcons(msg.data, msg.icons, removed)
    }
    for (const fn of [...(handlers[msg.type] || [])]) fn(msg.data)
  })
  function on(name, fn) {
    handlers[name].add(fn)
    return () => handlers[name].delete(fn)
  }
  if (page.location.hash === '#quick') {
    page.addEventListener('keydown', e => {
      if (!e.defaultPrevented && !e.repeat && e.key === 'Escape') request('escape')
    })
  }
  const drop = (cmd, files) => files?.length ? request(cmd, null, files) : Promise.resolve('')
  const bridge = Object.freeze({
    call: (cmd, arg) => request(cmd, arg),
    listen: fn => on('state', fn),
    onWarm: () => {},
    onInputLevel: (id, fn) => on('meter', data => { if (data.id === id) fn(data.level) }),
    onVolumeFeedback: fn => on('volume', fn),
    onShelfDrag: fn => on('dragging', fn),
    storeFolders: files => drop('folders-drop', files),
    storeFiles: files => drop('shelf-drop', files),
    recycle: files => drop('recycle', files),
    drop: files => drop('drop', files),
    dragFiles: paths => request('shelf-drag', paths),
  })
  Object.defineProperty(page, 'dock', { value: bridge })
  return bridge
}
