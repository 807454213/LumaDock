const { app, nativeImage, dialog, Menu, shell } = require('electron')
const { spawn } = require('node:child_process')
const fs = require('node:fs')
const path = require('node:path')
const model = require('./dock-model.cjs')

const lower = s => s.toLowerCase()

function sameWindows(a, b) {
  if (a.length !== b.length) return false
  for (let i = 0; i < a.length; i++) {
    const x = a[i]
    const y = b[i]
    if (
      x.hwnd !== y.hwnd ||
      x.pid !== y.pid ||
      x.path !== y.path ||
      x.title !== y.title ||
      x.maximized !== y.maximized ||
      x.fullscreen !== y.fullscreen
    ) {
      return false
    }
  }
  return true
}

// Own the launcher/window index and its icon cache together. No other module
// publishes a window list or chooses which asynchronous rebuild may win.
function create({ ui, store, panel, host, monitor, send, layout, preferences, mainMenu, popup, intercept }) {
  const cache = new Map()
  let launchers = []
  let items = []
  let windows = []
  let active = ''

  function geometry() {
    const { prefs } = store
    const a = monitor().workArea
    const side = prefs.position !== 'bottom'
    const length = side ? a.height : a.width
    const n = Math.max(1, items.length + 2 + Number(prefs.calendar))
    const margin = Math.ceil(prefs.size * (prefs.zoom - 1) * 0.8) + 14
    const step = Math.min(prefs.size + prefs.gap, Math.floor((length - 38 - 2 * margin) / n))
    const size = Math.min(prefs.size, Math.max(12, step - 4))
    const span = n * step + 38
    const thick = size + 26
    const depth = thick + 208
    const w = side ? depth : Math.min(length, span + 2 * margin)
    const h = side ? Math.min(length, span + 2 * margin) : depth
    const x = side
      ? prefs.position === 'left'
        ? a.x
        : a.x + a.width - w
      : a.x + Math.round((a.width - w) / 2)
    const y = side ? a.y + Math.round((a.height - h) / 2) : a.y + a.height - h
    return { x, y, w, h, side, step, size, span, thick, depth }
  }

  async function icon(entry) {
    if (cache.has(entry.path)) return cache.get(entry.path)
    let img
    try {
      if (entry.icon) {
        img = nativeImage.createFromPath(
          path.join(__dirname, 'personal-icons', path.basename(entry.icon)),
        )
      }
      if (!img || img.isEmpty()) img = await app.getFileIcon(entry.path, { size: 'large' })
    } catch {}
    const url = img && !img.isEmpty() ? img.toDataURL() : ''
    return url
  }

  let rev = 0
  async function rebuild() {
    const id = ++rev
    const map = new Map()
    // Normalize known launcher wrappers to their actual running executable name.
    const key = p => lower(p).replace(/dingtalklauncher\.exe$/, 'dingtalk.exe')

    for (const p of store.pins) {
      map.set(key(p.target || p.path), { ...p, pinned: true, wins: [] })
    }
    for (const w of windows) {
      if (
        !w.path ||
        w.pid === process.pid ||
        /\\(mydock|dock_64|dockmod64|windowhost|shellexperiencehost|startmenuexperiencehost|searchapp)\.exe$/i.test(
          w.path,
        )
      ) {
        continue
      }
      const k = key(w.path)
      let item = map.get(k)
      if (!item && store.prefs.showRunning && map.size < store.pins.length + 10) {
        item = { name: path.basename(w.path, '.exe'), path: w.path, wins: [], pinned: false }
        map.set(k, item)
      }
      if (item) item.wins.push({ hwnd: w.hwnd, title: w.title })
    }
    const next = await Promise.all([...map.values()].map(async p => ({ ...p, icon: await icon(p) })))
    if (id !== rev || ui.closing) return
    const previous = items.length
    // Only the winning rebuild may retain icons. Drop exited/unpinned paths.
    cache.clear()
    for (const item of next) cache.set(item.path, item.icon)
    launchers = next
    items = model.dockItems(next)
    const changed = previous !== items.length
    if (panel.is('group')) panel.position()
    if (ui.loaded && changed) layout()
    else if (ui.loaded) send()
  }

  async function readWindows() {
    if (ui.closing) return
    const [list, front] = await Promise.all([host.request('list'), host.request('foreground')])
    if (!ui.closing && Array.isArray(list)) {
      const current = list.find(w => w.hwnd === front)
      const name = current?.path ? path.basename(current.path, '.exe') : '桌面'
      const prev = active
      active = store.pins.find(p => lower(p.path) === lower(current?.path || ''))?.name || name
      if (!sameWindows(list, windows)) {
        windows = list
        await rebuild()
      } else if (active !== prev) {
        send()
      }
    }
  }

  async function open(entry) {
    const target = typeof entry === 'string' ? entry : entry.path
    const args = Array.isArray(entry?.args) ? entry.args.filter(a => typeof a === 'string') : []
    if (args.length > 0 && /\.exe$/i.test(target)) {
      try {
        const child = spawn(target, args, { detached: true, stdio: 'ignore' })
        child.unref()
        return
      } catch (err) {
        dialog.showErrorBox('无法打开', target + '\n' + err.message)
        return
      }
    }
    const error = await shell.openPath(target)
    if (error) dialog.showErrorBox('无法打开', target + '\n' + error)
  }

  function pin(paths) {
    for (const p of paths) {
      if (store.pins.length >= 24) {
        dialog.showMessageBox({ message: '已达到 24 个固定入口，请先移除不常用的应用。' })
        break
      }
      if (
        typeof p !== 'string' ||
        !path.isAbsolute(p) ||
        !fs.existsSync(p) ||
        store.pins.some(i => lower(i.path) === lower(p))
      ) {
        continue
      }
      if (!/\.(exe|lnk)$/i.test(p) && !fs.statSync(p).isDirectory()) continue
      let target
      if (/\.lnk$/i.test(p)) {
        try {
          target = shell.readShortcutLink(p).target
        } catch {
          continue
        }
      }
      store.pins.push({ path: p, name: path.parse(p).name, target })
    }
    store.save()
    return rebuild()
  }

  async function add() {
    const result = await dialog.showOpenDialog({
      title: '固定到 Luma Dock',
      properties: ['openFile', 'multiSelections'],
      filters: [{ name: '应用与快捷方式', extensions: ['exe', 'lnk'] }],
    })
    if (!result.canceled) await pin(result.filePaths)
  }

  function context(item) {
    if (!item) return popup(mainMenu())
    if (item.members) return popup(Menu.buildFromTemplate([
      { label: '打开分组', click: () => panel.fromDock('group', item.path) },
      { label: '解散分组并保留应用', click: () => editDock({ action: 'dissolve', target: item.path }) },
    ]))
    const grouping = []
    if (item.pinned && item.groupId) {
      grouping.push({ label: '移回 Dock', click: () => editDock({ action: 'extract', source: item.path, target: item.groupId }) })
    } else if (item.pinned) {
      const targets = items.filter(t => t.pinned && t.path !== item.path)
      if (targets.length) grouping.push({
        label: '加入或创建分组',
        submenu: targets.map(t => ({
          label: (t.members ? '加入「' + t.name + '」' : '与 ' + t.name + ' 成组').replaceAll('&', '&&'),
          click: () => editDock({ action: 'combine', source: item.path, target: t.path }),
        })),
      })
    }
    const rows = item.wins.map(w => ({
      label: w.title.slice(0, 65).replaceAll('&', '&&'),
      click: () => host.request('toggle ' + w.hwnd),
    }))
    popup(
      Menu.buildFromTemplate([
        ...rows,
        ...(rows.length ? [{ type: 'separator' }] : []),
        { label: '打开 ' + item.name, click: () => open(item) },
        ...grouping,
        item.pinned
          ? {
              label: '从 Dock 移除',
              click: () => storePins(model.normalize(store.pins.filter(v => v.path !== item.path))),
            }
          : { label: '固定到 Dock', click: () => pin([item.path]) },
        { type: 'separator' },
        { label: '添加应用…', click: add },
        { label: '设置…', click: preferences },
      ]),
    )
  }

  async function editDock(change) {
    return storePins(model.editPins(store.pins, change))
  }

  async function storePins(next) {
    if (next === store.pins || !store.replacePins(next)) return false
    if (panel.is('group') && !store.pins.some(p => p.groupId === panel.currentGroup)) panel.close()
    await rebuild()
    return true
  }

  function find(target) {
    return items.find(p => p.path === target) || launchers.find(p => p.path === target)
  }

  function activate(item, fromGroup) {
    if (!item) return
    if (item.members) return panel.fromDock('group', item.path)
    if (fromGroup) {
      if (intercept('group:open')) return true
      panel.close()
    }
    if (item.wins.length > 1) return context(item)
    if (item.wins.length) {
      const target = item.wins[0].hwnd
      if (store.prefs.minimize) {
        const g = geometry()
        const axis = (g.side ? g.h : g.w) / 2 - g.span / 2 + 19 + (items.findIndex(it => it === item || it.members?.includes(item)) + 0.5) * g.step
        const x = g.side
          ? store.prefs.position === 'left'
            ? 8 + g.thick / 2
            : g.w - 8 - g.thick / 2
          : axis
        const y = g.side ? axis : g.h - 8 - g.thick / 2
        const hwnd = ui.dock.getNativeWindowHandle().readBigUInt64LE().toString()
        const scale = monitor().scaleFactor
        return host.request(
          ['animate', target, hwnd, Math.round(x * scale), Math.round(y * scale)].join(' '),
        )
      }
      return host.request('toggle ' + target)
    }
    return open(item)
  }

  function toggle(hwnd) {
    if (windows.some(w => w.hwnd === hwnd)) return host.request('toggle ' + hwnd)
  }

  function preview(arg) {
    if (!store.prefs.preview || !windows.some(w => w.hwnd === arg.hwnd)) return false
    const hwnd = ui.dock.getNativeWindowHandle().readBigUInt64LE().toString()
    const scale = monitor().scaleFactor
    return host.request(
      ['preview', arg.hwnd, hwnd, ...arg.rect.map(n => Math.round(n * scale))].join(' '),
    )
  }

  return {
    get items() { return items },
    get active() { return active },
    geometry, rebuild, readWindows, open, pin, add, context, editDock, find, activate, toggle, preview,
  }
}

module.exports = { create }
