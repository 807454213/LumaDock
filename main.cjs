const {
  app,
  powerMonitor,
  powerSaveBlocker,
  BrowserWindow,
  ipcMain,
  Menu,
  Tray,
  screen,
  shell,
  dialog,
  nativeImage,
} = require('electron')
const fs = require('node:fs')
const path = require('node:path')
const host = require('./host.cjs')
const workspace = require('./workspace.cjs')
const { dockHit, barReveal, watchPointer } = require('./passthrough.cjs')
const weatherService = require('./weather.cjs')
const weather = weatherService.create()

const smoke = process.argv.includes('--smoke-test')
app.setName('Luma Dock')
if (smoke) {
  app.setPath('userData', fs.mkdtempSync(path.join(app.getPath('temp'), 'luma-test-')))
}

if (!app.requestSingleInstanceLock()) {
  app.quit()
} else {
  app.whenReady().then(start).catch(err => {
    dialog.showErrorBox('Luma Dock', err.message)
    app.quit()
  })
}

const settingsLinks = require('./settings-links.json')
const store = require('./prefs-store.cjs').create({
  file: path.join(app.getPath('userData'), 'dock.json'),
  initialPins: require('./default-pins.cjs'),
  log, showError: (title, message) => dialog.showErrorBox(title, message),
})

let dock = null
let topbar = null
let settings = null
let updateFocus = 0
let tray = null
let hidden = false
let hover = false
let menuOpen = false
let closing = false
let windowWatch
let loaded = false

const tested = []
const connections = require('./connections.cjs').create({ readonly: smoke })

const media = require('./media.cjs').create({ readonly: smoke, notify() {
  if (panel.is('media')) panel.position()
  send()
} })
function syncMedia() {
  const enabled = !closing && !topTucked && panel.warmClockEnabled() && store.prefs.islandMusic
  if (!enabled && panel.is('media')) panel.close()
  media.enable(enabled)
}

const hotspot = require('./hotspot.cjs').create({
  readonly: smoke,
  notify: refreshControls,
})

const devices = require('./devices.cjs').controller({
  powerSaveBlocker,
  onVolumeChange: volume => {
    if (store.prefs.volumeFeedback && !closing && topbar && !topbar.isDestroyed()) {
      topbar.webContents.send('volume-feedback', volume)
    }
  },
  readonly: smoke,
  notify: refreshControls,
})

function refreshControls() {
  if (!loaded || closing) return
  if (panel.is('controls')) panel.position()
  send()
}

const { create: createHardware, shouldWatchBrightness } = require('./hardware.cjs')
const watchBrightness = () => shouldWatchBrightness(store.prefs, topTucked)
const hardware = createHardware({
  onInputLevel(id, level) {
    if (!closing && panel.is('volume') && panel.soundPage === 'input' && panel.window?.isVisible()) {
      panel.window.webContents.send('input-level', id, level)
    }
  },
  watchBrightness,
  readonly: smoke,
  notify(mode, action) {
    if (!loaded || closing) return
    if (mode === 'brightness') {
      const current = hardware.primary()
      devices.state.brightness = current?.value ?? null
      devices.state.brightnessWritable = !!current?.writable
      if (panel.is('brightness')) panel.position()
    }
    if ((mode === 'battery' || mode === 'volume') && panel.is(mode)) panel.position()
    if (mode === 'volume' && action === 'select') devices.read()
    send()
  },
})

// Windows and the current item list can change during async native work.
// Controllers read the live references without owning the app lifecycle.
const ui = {
  get dock() { return dock },
  get topbar() { return topbar },
  get items() { return apps.items },
  get loaded() { return loaded },
  get closing() { return closing },
  get menuOpen() { return menuOpen },
  get topTucked() { return topTucked },
}
const panel = require('./quick-panel.cjs').create({
  ui, store, hardware, devices, media, hotspot, smoke, intercept, log,
  createWindow: child => create('quick', undefined, child),
  refreshFrame: () => windowWatch?.frame(),
  barBounds, monitor, geometry: () => apps.geometry(), send,
})
const apps = require('./dock-apps.cjs').create({
  ui, store, panel, host, monitor, send, layout, preferences, mainMenu, popup, intercept,
})

const winset = new Set()
const sendState = require('./state.cjs').createSender()

function log(err) {
  try {
    fs.appendFileSync(
      path.join(app.getPath('userData'), 'errors.log'),
      new Date().toISOString() + ' ' + String(err) + '\n',
    )
  } catch {}
}

const startup = require('./startup.cjs').create(app, process.execPath)
let loginRevision = 0
function syncAutoStart(requested) {
  if (smoke || !app.isPackaged) return
  try {
    if (requested !== undefined) startup.set(requested)
    store.prefs.autoStart = startup.enabled()
    if (requested !== undefined && store.prefs.autoStart !== requested) {
      throw Error('Windows did not confirm the startup setting')
    }
  } catch (err) {
    log(err)
    try { store.prefs.autoStart = startup.enabled() } catch { store.prefs.autoStart = false }
    loginRevision++
    if (requested !== undefined) dialog.showErrorBox('Luma Dock', '未能确认开机自启更改，请检查 Windows 的启动应用设置。')
  }
}

function monitor() {
  if (store.prefs.display === 'primary') return screen.getPrimaryDisplay()
  return (
    screen.getAllDisplays().find(d => String(d.id) === store.prefs.display) || screen.getPrimaryDisplay()
  )
}

let barRect = null
function barBounds() {
  const d = monitor()
  const a = d.workArea
  if (barRect && screen.getDisplayMatching(barRect).id === d.id) return barRect
  return { x: a.x, y: a.y, width: a.width, height: 39 }
}

const reservation = workspace(
  screen,
  rect => {
    barRect = rect
    if (loaded && !closing) layout()
  },
  log,
)

function layout() {
  if (!dock || closing) return
  host.request('unpreview')
  if (!smoke) reservation.sync(store.prefs.top ? monitor() : null)
  dockArea = apps.geometry()
  topArea = barBounds()
  const { x, y, w, h } = dockArea
  dock.setBounds({ x, y, width: w, height: h })
  pointerWatch?.wake()
  // Only an explicit preference change releases the bar. Moving a window over
  // it or entering fullscreen still uses the existing instant hide/show path.
  if (store.prefs.top) {
    topbar ??= create('finder')
    topbar.setBounds(topArea)
  } else if (topbar) {
    const old = topbar
    topbar = null
    old.destroy()
  }
  windowWatch?.frame()
  panel.layout()
  if (topbar && !topTucked && !topbar.isVisible()) topbar.showInactive()
  send()
}

function send(windows = winset, ready = false) {
  if (closing) return
  const state = {
    prefs: store.prefs, loginRevision, updateFocus, updateInfo: updates.state,
    items: apps.items, active: apps.active, hidden, geo: dockArea,
    devices: devices.state, hardware: hardware.state, media: media.state, hotspot: hotspot.state,
    folderPaths: store.folderPaths, shelfPaths: store.shelfPaths,
    deadline: utilities.deadline, ...panel.snapshot(),
    displays: () => screen.getAllDisplays().map((d, i) => ({
      id: String(d.id),
      name: d.label || '显示器 ' + (i + 1),
    })),
  }
  for (const win of windows) {
    if (!win || win.isDestroyed()) continue
    const kind = win === dock ? 'dock' : win === topbar ? 'finder' : win === settings ? 'settings' : 'quick'
    sendState(win.webContents, kind, state, ready)
  }
}

function windowOptions(kind) {
  const normal = kind === 'settings'
  return {
    show: false,
    paintWhenInitiallyHidden: kind !== 'quick',
    width: normal ? 640 : kind === 'quick' ? 1 : 500,
    height: normal ? Math.min(730, monitor().workArea.height - 50) : kind === 'quick' ? 1 : 110,
    useContentSize: true,
    frame: normal,
    transparent: !normal,
    backgroundColor: normal ? '#f3f6fa' : '#00000000',
    alwaysOnTop: !normal,
    skipTaskbar: !normal,
    focusable: normal || kind === 'quick',
    resizable: normal,
    minWidth: normal ? 560 : 0,
    minHeight: normal ? 480 : 0,
    hasShadow: normal,
    autoHideMenuBar: true,
    title: normal ? 'Luma Dock · 设置' : 'Luma Dock',
    webPreferences: {
      preload: path.join(__dirname, 'preload.cjs'),
      sandbox: true,
      contextIsolation: true,
      nodeIntegration: false,
    },
  }
}

function create(kind, section, child) {
  const normal = kind === 'settings'
  const win = child || new BrowserWindow(windowOptions(kind))
  if (normal) win.on('focus', () => {
    const previous = store.prefs.autoStart
    syncAutoStart()
    if (previous !== store.prefs.autoStart) { store.save(); send() }
  })
  if (!normal) win.setAlwaysOnTop(true, kind === 'quick' ? 'pop-up-menu' : 'floating')
  winset.add(win)
  win.on('closed', () => {
    winset.delete(win)
    if (normal) {
      settings = null
    } else if (!closing && (win === dock || win === topbar)) {
      app.quit()
    }
  })

  const wc = win.webContents
  // Forwarded motion reaches the transparent Dock even when clicks pass
  // through. Wake on approach, before React's icon hover/preview timer.
  if (kind === 'dock') wc.on('before-mouse-event', (_, mouse) => {
    if (mouse.type === 'mouseMove' || mouse.type === 'mouseEnter') pointerWatch?.wake()
  })
  if (kind === 'dock') panel.bindDock(wc, () => windowOptions('quick'))
  else wc.setWindowOpenHandler(() => ({ action: 'deny' }))
  wc.on('will-navigate', event => event.preventDefault())
  if (normal) wc.on('did-finish-load', () => win.show())

  let crashes = []
  wc.on('render-process-gone', (_, details) => {
    if (closing) return
    if (win === panel.window && panel.mode === 'volume' && panel.soundPage === 'input') panel.close()
    if (kind === 'dock') {
      hover = false
      host.request('unpreview')
    }
    log(kind + ' ' + details.reason)
    crashes = crashes.filter(t => Date.now() - t < 60000)
    if (crashes.length < 3) {
      crashes.push(Date.now())
      setTimeout(() => {
        if (!win.isDestroyed()) wc.reload()
      }, 900)
    } else {
      dialog.showErrorBox('Luma Dock', '界面连续异常，已停止自动重载。请从托盘退出后重新打开。')
    }
  })

  if (smoke) {
    wc.on('console-message', (_, details) => {
      if (['error', 'warning'].includes(details.level)) log(details.message)
    })
  }
  win.loadFile(path.join(__dirname, 'dist/index.html'), {
    query: child ? { warm: '1' } : undefined,
    hash: section ? 'settings-' + section : kind,
  })
  return win
}

function preferences() {
  if (!settings) settings = create('settings')
  else {
    settings.show()
    settings.focus()
  }
}

const updateSource = require('./updates.cjs')
const installRoot = path.dirname(process.execPath)
const marker = path.join(app.getPath('userData'), 'notified-version.txt')
function readNotified() {
  try { return fs.readFileSync(marker, 'utf8').trim() } catch { return '' }
}
async function refreshDownload(next) {
  if (!app.isPackaged || !next.download || !next.digest) return
  try {
    next.savedBytes = await require('./installer.cjs').savedBytes(next, installRoot)
  } catch (err) { next.savedBytes = 0; log(err) }
}
const updates = updateSource.create({
  async check() {
    const next = await updateSource.latest()
    if (updateSource.compare(next.version, updates.state.current) > 0) await refreshDownload(next)
    return next
  },
  lastNotified: readNotified(),
  enabled: () => app.isPackaged && !smoke && store.prefs.autoUpdates === true,
  changed() {
    const next = updates.state.available
    tray?.setToolTip(next ? 'Luma Dock · 可更新至 v' + next.version : 'Luma Dock · 右键打开菜单')
    send()
  },
  notify(next, manual) {
    if (!manual) {
      tray.displayBalloon({
        title: 'Luma Dock v' + next.version + ' 已发布',
        content: '点击查看更新内容和 Windows 免安装版下载选项。',
        respectQuietTime: true,
      })
    }
    try { fs.writeFileSync(marker, next.version) } catch (err) { log(err) }
  },
})

let installing = null
async function installUpdate(next) {
  if (installing || closing || smoke || !app.isPackaged || path.basename(process.execPath).toLowerCase() !== 'lumadock.exe') return
  const installer = require('./installer.cjs')
  installing = new AbortController()
  function progress(label, percent, resumable = false, stats) {
    const previous = updates.state.progress
    updates.state.progress = { label, percent, resumable, stats }
    if (closing) return
    if (settings && !settings.isDestroyed() && previous?.percent !== percent) settings.setProgressBar(percent / 100)
    send([settings, topbar])
  }
  try {
    preferences()
    progress('正在连接 GitHub', Math.floor((next.savedBytes || 0) * 100 / next.size), true)
    const { signal } = installing
    const work = await installer.prepare(next, installRoot, progress, signal)
    progress('正在重启', 100)
    await installer.handoff(work, signal)
    app.quit()
  } catch (error) {
    if (!closing) await refreshDownload(next)
    if (!closing && !installing.signal.aborted) {
      log(error)
      const reason = error.code === 'EPERM' || error.code === 'EACCES' ? '当前目录不可写，请把软件移至可写目录。'
        : error.code === 'ENOSPC' ? '磁盘空间不足。'
        : error.name === 'TimeoutError' ? '更新超时，请检查网络后重试。'
        : /[\u4e00-\u9fa5]/.test(error.message) ? error.message : '请检查网络和磁盘空间后重试。'
      const hint = next.savedBytes ? '已保留下载进度，可在设置中继续下载。' : '当前版本仍可正常使用。'
      dialog.showErrorBox('更新未完成', reason + '\n' + hint)
    }
  } finally {
    installing = null
    updates.state.progress = null
    if (!closing) {
      settings?.setProgressBar(-1)
      send()
    }
  }
}

function confirmStartup() {
  if (smoke || !app.isPackaged) return
  const arg = process.argv.find(v => /^--luma-update=\.luma-update-[A-Za-z0-9]{6}$/.test(v))
  if (!arg) return
  const work = path.join(path.dirname(process.execPath), arg.split('=')[1])
  if (fs.existsSync(path.join(work, 'commit'))) {
    try { fs.writeFileSync(path.join(work, 'started'), String(process.pid), { flag: 'wx' }) }
    catch (err) { log(err) }
  }
}

let updateDialog = false
async function reviewUpdate(checkNow = false) {
  if (installing && !closing) return preferences()
  if (smoke || closing || updateDialog) return
  updateDialog = true
  try {
    const { current } = updates.state
    const result = checkNow ? await updates.run(true) : updates.state.available
    if (closing) return
    const next = result && updates.state.available
    const canInstall = next?.download && /^sha256:[a-f0-9]{64}$/.test(next.digest) && app.isPackaged
    const resume = canInstall && next.savedBytes > 0
    const saved = resume ? '已下载 ' + Math.floor(next.savedBytes * 100 / next.size) + '%，共 ' : '下载 '
    const buttons = next
      ? [...(canInstall ? [resume ? '继续下载并更新' : '下载并更新'] : []), '查看更新内容', '稍后']
      : ['打开发布页', '关闭']
    const { response } = await dialog.showMessageBox({
      title: 'Luma Dock · 软件更新',
      type: 'info',
      message: next ? '发现新版本 v' + next.version : result ? '暂无更新' : '暂时无法检查更新',
      detail: '当前版本 v' + current + '\n' + (next
        ? canInstall ? saved + Math.ceil(next.size / 1048576) + ' MB，校验并解压后自动重启 Luma Dock。你的设置会保留。' : '暂未提供可自动校验的安装包，请前往发布页查看。'
        : result ? 'GitHub 最新正式版为 v' + result.version : '请检查网络连接，或稍后重试。'),
      buttons, defaultId: next ? buttons.length - 2 : 1, cancelId: buttons.length - 1,
    })
    if (response !== buttons.length - 1 && !closing) {
      if (response === 0 && canInstall) return await installUpdate(next)
      await shell.openExternal(next?.page ?? updateSource.releases)
    }
  } catch (err) {
    log(err)
    if (!closing) dialog.showErrorBox('软件更新', '无法打开 GitHub 发布页，请检查默认浏览器。')
  } finally { updateDialog = false }
}

function mainMenu() {
  return Menu.buildFromTemplate([
    { label: 'Luma Dock 设置…', click: preferences },
    ...(updates.state.available ? [{
      label: '更新至 v' + updates.state.available.version + '…', click: () => reviewUpdate(),
    }] : []),
    { label: updates.state.checking ? '正在检查更新…' : '检查更新…', enabled: !updates.state.checking, click: () => reviewUpdate(true) },
    { label: '添加应用或快捷方式…', click: apps.add },
    {
      label: '自动隐藏',
      type: 'checkbox',
      checked: store.prefs.hide,
      click: () => change({ hide: !store.prefs.hide }),
    },
    {
      label: '显示顶部栏',
      type: 'checkbox',
      checked: store.prefs.top,
      click: () => change({ top: !store.prefs.top }),
    },
    { type: 'separator' },
    { label: '退出 Luma Dock', click: () => app.quit() },
  ])
}

function popup(menu) {
  menuOpen = true
  pointerWatch?.wake()
  host.request('unpreview')
  menu.popup({
    callback: () => {
      menuOpen = false
      hover = false
      windowWatch?.frame()
    },
  })
}

function change(obj) {
  const warmed = panel.warmClockEnabled()
  const watched = watchBrightness()
  const applied = store.change(obj, () => { if (panel.open) panel.close() })
  if (!applied) return
  const warmChanged = warmed !== panel.warmClockEnabled()
  if (warmChanged) panel.syncWarm()
  if (!watched && watchBrightness()) hardware.run({ mode: 'brightness' })
  if (warmChanged || 'islandMusic' in obj || 'top' in obj) syncMedia()
  if (Object.hasOwn(obj, 'folderShortcut')) panel.registerFolderShortcut()
  if (typeof obj.autoUpdates === 'boolean') updates.configure()
  if (typeof obj.autoStart === 'boolean') syncAutoStart(obj.autoStart)

  if (!applied.light) hidden = false
  store.save()
  if (applied.light) return send()
  apps.rebuild()
  layout()
}

async function openSettingsLink(key) {
  if (typeof key !== 'string' || !Object.hasOwn(settingsLinks, key)) return false
  panel.close()
  const [label, uri] = settingsLinks[key]
  if (smoke) {
    tested.push('settings:' + key + '=' + (uri || 'luma'))
    return true
  }
  if (!uri) {
    preferences()
    return true
  }
  try {
    await shell.openExternal(uri)
    return true
  } catch (err) {
    log(err)
    dialog.showErrorBox('Luma Dock', '未能打开 Windows 的' + label + '设置。')
    return false
  }
}

function system(key) {
  if (key === 'notifications') {
    panel.close()
    if (intercept('notifications')) return true
    return host.request(Number(require('node:os').release().split('.')[2]) >= 22000 ? 'notifications11' : 'notifications10')
  }
  if (key === 'trash') return panel.fromDock('trash')
  if (key === 'desktop') return host.request('minimize-all')
  if (key === 'menu') {
    panel.close()
    return popup(mainMenu())
  }
  if (key === 'settings') return preferences()
  if (key === 'calendar') return panel.show({ mode:'calendar', x:screen.getCursorScreenPoint().x - barBounds().x }, { viaDock: true })
}

function intercept(action) {
  if (smoke) tested.push(action)
  return smoke
}

const utilities = require('./utilities.cjs').create({
  shell, host, intercept, notify: () => send(),
  error: message => dialog.showErrorBox('Luma Dock', message),
  confirm: (message, detail, action) => panel.modal(async () => {
    if (smoke) return true
    const options = { type: 'warning', title: 'Luma Dock', message, detail,
      buttons: ['取消', action], defaultId: 0, cancelId: 0, noLink: true }
    const result = panel.open ? await dialog.showMessageBox(panel.window, options) : await dialog.showMessageBox(options)
    return !closing && result.response === 1
  }),
})

ipcMain.handle('shelf-drag', panel.dragShelf)
ipcMain.handle('dock', async (event, cmd, arg) => {
  const sender = [...winset].find(w => w.webContents === event.sender)
  if (closing || !sender) return
  const inPanel = mode => event.sender === panel.window?.webContents && panel.is(mode)
  switch (cmd) {
    case 'file-hover':
      panel.fileHover(sender, arg)
      break
    case 'folders-drop':
      if (Array.isArray(arg) && arg.length && (sender === topbar || inPanel('folders'))) {
        return panel.dropFolders(arg, inPanel('folders'))
      }
      break
    case 'shelf-drop':
      if (Array.isArray(arg) && (event.sender === topbar?.webContents || inPanel('shelf'))) {
        const message = panel.addShelfPaths(arg)
        if (message && event.sender === topbar?.webContents && !smoke) {
          await panel.modal(() => dialog.showMessageBox({ type: 'info', title: '文件暂存架', message }))
        }
        return message
      }
      break
    case 'shelf':
      if (inPanel('shelf') && arg) return panel.shelfAction(arg)
      break
    case 'power':
      if (inPanel('power') && arg) {
        const ok = await utilities.power(arg)
        if (ok && !['cancel', 'schedule'].includes(arg.action) && inPanel('power') && !smoke) panel.close()
        return ok
      }
      break
    case 'recycle':
      if (event.sender === dock?.webContents || inPanel('trash')) return utilities.trash('drop', arg)
      break
    case 'trash':
      if (inPanel('trash') || (event.sender === dock?.webContents && arg === 'open')) return utilities.trash(arg)
      break
    case 'group':
      if (inPanel('group') && ['rename', 'dissolve', 'extract'].includes(arg?.action)) {
        return apps.editDock({ ...arg, target: panel.currentGroup })
      }
      break
    case 'combine':
      if (event.sender === dock?.webContents && Array.isArray(arg)) return apps.editDock({ action: 'combine', source: arg[0], target: arg[1] })
      break
    case 'island-cover':
      if (event.sender !== topbar?.webContents || !panel.warmClockEnabled() || !store.prefs.islandMusic || topTucked) return null
      // Return only the small tile to the requesting bar. Cover bytes never
      // enter a state snapshot or a periodic broadcast.
      return require('./island-art.cjs').thumbnail(nativeImage, await media.cover(arg))
    case 'media-cover':
      if (inPanel('media')) return media.cover(arg)
      return null
    case 'media':
      if (arg?.action === 'seek' && !inPanel('media')) return false
      if (event.sender === topbar?.webContents || inPanel('media')) {
        return media.control(arg?.action, arg?.source, arg)
      }
      return false
    case 'folder-shortcut':
      if (inPanel('folders')) return panel.folderAction(arg)
      break
    case 'weather-search':
    case 'weather-day':
    case 'weather-week':
    case 'weather-city':
    case 'weather-source': {
      if (!inPanel('calendar')) return
      if (cmd === 'weather-search') return weather.search(arg)
      if (cmd === 'weather-week') return weather.week(store.prefs.weatherCity)
      if (cmd === 'weather-day') return weather.day(store.prefs.weatherCity, arg)
      if (cmd === 'weather-source') return shell.openExternal('https://open-meteo.com/')
      if (!weatherService.validCity(arg)) return false
      store.prefs.weatherCity = { name:arg.name, region:String(arg.region || '').slice(0,160),
        lat:arg.lat, lon:arg.lon, zone:String(arg.zone || 'UTC').slice(0,80) }
      store.save()
      send()
      return true
    }
    case 'prime-clock':
      if (sender === topbar && typeof arg === 'boolean') panel.primeClock(arg)
      return
    case 'open-update':
      if (sender !== topbar || !updates.state.progress?.stats) return false
      panel.close()
      ++updateFocus
      preferences()
      send([settings])
      return true
    case 'quick':
      if (event.sender === topbar?.webContents) return panel.show(arg)
      break
    case 'quick-painted':
      if (sender === panel.window && Number.isSafeInteger(arg)) panel.painted(arg)
      return
    case 'center-page':
      if (!panel.open || panel.window?.webContents !== event.sender) return false
      return panel.centerPage(arg)
    case 'sound-page':
      if (!inPanel('volume')) return false
      return panel.changeSoundPage(arg)
    case 'hotspot':
      if (!inPanel('controls') || typeof arg !== 'boolean') return false
      if (smoke) { tested.push('hotspot:' + arg); return false }
      return hotspot.set(arg)
    case 'center-action':
      if (!inPanel('controls')) return false
      if (!['screenshot', 'calculator', 'desktop', 'settings', 'windows-settings', 'hotspot-settings'].includes(arg)) return false
      if (smoke) { tested.push('shortcut:' + arg); return true }
      panel.close()
      try {
        if (arg === 'calculator') return await apps.open(path.join(process.env.SystemRoot, 'System32', 'calc.exe'))
        if (arg === 'screenshot') {
          await new Promise(resolve => setTimeout(resolve, 160))
          return await shell.openExternal('ms-screenclip:')
        }
        if (arg === 'windows-settings') return await shell.openExternal('ms-settings:')
        if (arg === 'hotspot-settings') return await shell.openExternal('ms-settings:network-mobilehotspot')
        return await system(arg)
      } catch (err) {
        log(err)
        dialog.showErrorBox('控制中心', 'Windows 无法执行此快捷操作，请检查对应的系统组件。')
        return false
      }
    case 'connections':
      if (!panel.open || panel.window?.webContents !== event.sender || arg?.mode !== panel.mode) {
        return { items: [], error: '请重新打开面板' }
      }
      return connections.run(arg)
    case 'dismiss':
      return panel.close()
    case 'watch-input':
      if (!inPanel('volume') || panel.soundPage !== 'input' || !panel.window.isVisible()) return false
      return hardware.watchInput(arg)
    case 'hardware':
      if (!panel.open || panel.window?.webContents !== event.sender || arg?.mode !== panel.mode) {
        return false
      }
      if (smoke && arg.action !== 'list') tested.push(arg.mode + ':' + arg.action)
      return hardware.run(arg)
    case 'device':
      if (event.sender === topbar?.webContents || event.sender === panel.window?.webContents) {
        return panel.applyDevice(arg)
      }
      break
    case 'refresh':
      devices.read()
      break
    case 'warm-ready':
      if (sender !== panel.window || dock.isDestroyed()) return
      dock.webContents.send('prewarm-quick', 'attach')
      send([sender], true)
      break
    case 'ready':
      // Only the full quick app (including an early-click fallback) sends
      // 'ready'. The shared island shell identifies itself via 'warm-ready'.
      if (sender === panel.window) panel.toolsReady()
      send([sender], true)
      break
    case 'dock-started':
      if (sender === dock) {
        confirmStartup()
        panel.scheduleWarmPanel()
      }
      break
    case 'settings-link':
      return event.sender === topbar?.webContents && openSettingsLink(arg)
    case 'system':
      return system(arg)
    case 'cancel-update':
      if (event.sender === settings?.webContents && updates.state.progress?.label !== '正在重启') installing?.abort()
      break
    case 'review-update':
      if (event.sender === settings?.webContents) return reviewUpdate(!updates.state.available)
      break
    case 'pref':
      return change(arg)
    case 'add':
      return apps.add()
    case 'drop':
      return apps.pin(arg)
    case 'menu':
      return apps.context(apps.find(arg))
    case 'hover':
      if (sender !== dock || typeof arg !== 'boolean') return
      hover = arg
      if (hover) pointerWatch?.wake()
      break
    case 'open':
      return apps.activate(apps.find(arg), inPanel('group'))
    case 'toggle':
      return apps.toggle(arg)
    case 'move':
      if (event.sender === dock?.webContents && Array.isArray(arg)) return apps.editDock({ action: 'move', source: arg[0], target: arg[1] })
      break
    case 'unpreview':
      return host.request('unpreview')
    case 'preview':
      return apps.preview(arg)
  }
})

let overlap = false
let full = false
let topTucked = false
let revealAt = 0

async function readFrame() {
  if (closing || smoke) return
  const frame = await host.request('front-frame')
  if (closing) return
  if (frame?.pid !== process.pid) {
    const bar = screen.dipToScreenRect(null, barBounds())
    const onBar = workspace.intersects(frame, bar)
    full = onBar && frame.fullscreen
    overlap = onBar && !full
  } else if (!panel.open && !menuOpen) {
    overlap = false
    full = false
  }
  if (overlap || full) pointerWatch?.wake()
}

let lastInside = 0
let ignored = false
let dockArea, topArea, pointerWatch

function passthrough() {
  if (closing || !loaded) return
  // Use the actual layout until the next display, settings or item change.
  const pos = screen.getCursorScreenPoint()
  const now = Date.now()
  revealAt = barReveal(topArea, pos, overlap, revealAt, now)

  const tuck =
    !panel.open && !menuOpen && !smoke && (full || (overlap && (!revealAt || now < revealAt)))
  if (tuck !== topTucked) {
    topTucked = tuck
    syncMedia()
    if (tuck) {
      panel.primeClock(false)
      topbar?.hide()
    } else topbar?.showInactive()
  }

  const { inside, near } = dockHit(dockArea, pos, store.prefs.position, hidden, hover)
  if (inside || menuOpen) lastInside = now
  if (!inside && hover && !menuOpen) {
    hover = false
    host.request('unpreview')
  }
  const hide = (store.prefs.hide || full) && now - lastInside > 650
  if (hide !== hidden) {
    hidden = hide
    send()
    if (hide) host.request('unpreview')
  }
  if (ignored === inside) {
    ignored = !inside
    dock.setIgnoreMouseEvents(ignored, { forward: true })
  }
  return { near, autoHide: store.prefs.hide, hidden, hover, menuOpen, overlap, full }
}

async function start() {
  Menu.setApplicationMenu(null)
  store.load()
  if (!smoke && app.isPackaged) {
    try {
      const paths = await host.request('login-paths')
      if (paths) startup.migrate(paths)
    } catch (err) { log(err) }
    const previous = store.prefs.autoStart
    syncAutoStart()
    if (previous !== store.prefs.autoStart) store.save()
  }

  await apps.rebuild()
  dock = create('dock')
  store.normalizeShortcut()
  panel.registerFolderShortcut()
  loaded = true
  layout()
  dock.showInactive()
  devices.start()
  hardware.start()
  syncMedia()

  tray = new Tray(
    nativeImage.createFromPath(path.join(__dirname, 'luma.png')).resize({ width: 24, height: 24 }),
  )
  tray.setToolTip('Luma Dock · 右键打开菜单')
  tray.on('balloon-click', () => reviewUpdate())
  updates.start()
  if (!smoke && process.argv.includes('--luma-rollback')) tray.displayBalloon({ title: '更新未完成', content: '已恢复原版本。请稍后重试。' })
  tray.on('click', preferences)
  tray.on('right-click', () => popup(mainMenu()))

  app.on('second-instance', preferences)
  for (const ev of ['display-metrics-changed', 'display-added', 'display-removed']) {
    screen.on(ev, (_, display, metrics) => {
      layout()
      // Reserving or releasing the AppBar only changes workArea.
      if (!metrics || metrics.some(k => k !== 'workArea')) hardware.run({ mode: 'brightness' })
    })
  }

  pointerWatch = watchPointer(passthrough)
  windowWatch = host.watch({ readFrame, readList: apps.readWindows, wake: refreshDevices })
  powerMonitor.on('resume', resume)
  powerMonitor.on('unlock-screen', resume)

  if (!smoke && process.argv.includes('--icons')) settings = create('settings', 'icons')
  else if (!smoke && process.argv.includes('--bar')) settings = create('settings', 'bar')
  if (smoke) {
    require('./smoke.cjs')({
      app,
      dock,
      topbar,
      getTopbar: () => topbar,
      preferences,
      getSettings: () => settings,
      getQuick: () => panel.window,
      change,
      host,
      devices, hardware, media, updates, utilities, send,
      tested,
      connections,
    })
  }
}

function resume() {
  if (closing) return
  pointerWatch?.wake()
  utilities.resume()
  windowWatch.refresh()
  media.refresh()
  refreshDevices()
}

function refreshDevices() {
  if (closing) return
  devices.read()
  if (watchBrightness() || (panel.open && ['brightness', 'controls'].includes(panel.mode))) hardware.run({ mode: 'brightness' })
}

app.on('before-quit', () => {
  closing = true
  utilities.stop()
  if (windowWatch) {
    powerMonitor.off('resume', resume)
    powerMonitor.off('unlock-screen', resume)
    windowWatch.stop()
  }
  pointerWatch?.stop()
  panel.stop()
  installing?.abort()
  updates.stop()
  reservation.stop()
  media.enable(false)
  hardware.stop()
  hotspot.stop()
  connections.stop()
  devices.stop()
  host.stop()
})
