const {
  app,
  powerMonitor,
  powerSaveBlocker,
  globalShortcut,
  BrowserWindow,
  ipcMain,
  Menu,
  Tray,
  screen,
  shell,
  dialog,
  nativeImage,
} = require('electron')
const { spawn } = require('node:child_process')
const fs = require('node:fs')
const path = require('node:path')
const model = require('./dock-model.cjs')
const { mergePaths, SHELF_LIMIT } = model
const host = require('./host.cjs')
const workspace = require('./workspace.cjs')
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

const file = path.join(app.getPath('userData'), 'dock.json')
const barLayout = require('./bar-layout.json')
const barKeys = [...barLayout.left, ...barLayout.right]
const barStyle = require('./bar-style.json')
const islandThemes = require('./island-themes.json')
const settingsLinks = require('./settings-links.json')

function validBar(value) {
  if (!Array.isArray(value?.left) || !Array.isArray(value.right) || !Array.isArray(value.hidden)) {
    return false
  }
  const keys = [...value.left, ...value.right]
  return (
    (value.positions === undefined || (value.positions && typeof value.positions === 'object' &&
      !Array.isArray(value.positions) && Object.entries(value.positions).every(([key, x]) =>
        barKeys.includes(key) && Number.isFinite(x) && x >= 0 && x <= 1))) &&
    keys.length === barKeys.length &&
    barKeys.every(key => keys.includes(key)) &&
    new Set(value.hidden).size === value.hidden.length &&
    value.hidden.every(key => barKeys.includes(key))
  )
}

function validStyle(key, value) {
  if (key === 'islandTheme') return typeof value === 'string' && Object.hasOwn(islandThemes, value)
  if (key === 'dateFormat') return ['short', 'long', 'iso', 'slash', 'md', 'none'].includes(value)
  if (key === 'timeFormat') return ['12', '24'].includes(value)
  if (key === 'barIconSize') return Number.isInteger(value) && value >= 12 && value <= 26
  if (key === 'barGap') return Number.isInteger(value) && value >= 4 && value <= 32
  return typeof value === 'boolean'
}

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

const folderShortcuts = require('./folder-shortcuts.json')
const defaults = {
  folderShortcut: folderShortcuts[0],
  ...barStyle,
  barLayout,
  devicePack: 'original',
  dockPack: 'original',
  size: 52,
  zoom: 1.7,
  gap: 10,
  position: 'bottom',
  hide: false,
  top: true,
  bounce: true,
  clickMotion: true,
  preview: true,
  volumeFeedback: true,
  autoUpdates: true,
  showRunning: true,
  calendar: true,
  autoStart: false,
  display: 'primary',
  theme: 'ocean',
  motion: true,
  minimize: true,
  barOpacity: 28,
  dockOpacity: 48,
}

let prefs = { ...defaults }
let shelfPaths = []
let shelfDragIcon
let launchers = []
let currentGroup
let folderPaths = []
let modalOpen = false
let activeFolderShortcut = null

function registerFolderShortcut() {
  if (activeFolderShortcut) globalShortcut.unregister(activeFolderShortcut)
  activeFolderShortcut = null
  if (smoke || prefs.folderShortcut === 'off') return
  const key = prefs.folderShortcut
  if (globalShortcut.register(key, () => {
    if (!closing && !modalOpen) showQuick({ mode: 'folders', x: barBounds().width / 2 })
  })) activeFolderShortcut = key
}
let pins = require('./default-pins.cjs')
let dock = null
let topbar = null
let settings = null
let updateFocus = 0
let tray = null
let items = []
let active = ''
let windows = []
let hidden = false
let hover = false
let menuOpen = false
let closing = false
let windowWatch
let loaded = false

const tested = []
const connections = require('./connections.cjs').create({ readonly: smoke })

let quick = null
let quickOpen = false
let quickIdleTimer, warmTimer
let clockPrimed = false
let warmRequested = false
// Only a panel which has actually loaded secondary views needs an idle reset.
const QUICK_IDLE_MS = 25000
let quickToolsLoaded = false
let quickMode = 'controls'
let soundPage = 'output'
let quickFromDock = false
let quickX = 0
let fromCenter = false
const media = require('./media.cjs').create({ readonly: smoke, notify() {
  if (quickOpen && quickMode === 'media') positionQuick()
  send()
} })
function syncMedia() {
  const enabled = !closing && !topTucked && warmClockEnabled() && prefs.islandMusic
  if (!enabled && quickOpen && quickMode === 'media') closeQuick()
  media.enable(enabled)
}

const hotspot = require('./hotspot.cjs').create({
  readonly: smoke,
  notify: refreshControls,
})

const devices = require('./devices.cjs').controller({
  powerSaveBlocker,
  onVolumeChange: volume => {
    if (prefs.volumeFeedback && !closing && topbar && !topbar.isDestroyed()) {
      topbar.webContents.send('volume-feedback', volume)
    }
  },
  readonly: smoke,
  notify: refreshControls,
})

function refreshControls() {
  if (!loaded || closing) return
  if (quickOpen && quickMode === 'controls') positionQuick()
  send()
}

const { create: createHardware, shouldWatchBrightness } = require('./hardware.cjs')
const watchBrightness = () => shouldWatchBrightness(prefs, topTucked)
const hardware = createHardware({
  onInputLevel(id, level) {
    if (!closing && quickOpen && quickMode === 'volume' && soundPage === 'input' && quick?.isVisible()) {
      quick.webContents.send('input-level', id, level)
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
      if (quickOpen && quickMode === 'brightness') positionQuick()
    }
    if ((mode === 'battery' || mode === 'volume') && quickOpen && quickMode === mode) positionQuick()
    if (mode === 'volume' && action === 'select') devices.read()
    send()
  },
})

const panelHeights = {
  shelf: 358,
  trash: 232,
  group: 278,
  power: 335,
  media: 132,
  folders: 94,
  controls: 464,
  calendar: 484,
  wifi: 524,
  bluetooth: 524,
  volume: 312,
  brightness: 415,
  battery: 454,
}

// A same-site child shares the Dock renderer, without a separate idle Chromium
// process. It subscribes to state but mounts no view until quickOpen becomes true.
function warmClockEnabled() {
  return prefs.top && prefs.centerClock && prefs.clockStatus && !prefs.barLayout.hidden.includes('calendar')
}

function scheduleWarmPanel() {
  clearTimeout(warmTimer)
  warmRequested = false
  if (closing || !loaded || !warmClockEnabled() || quick) return
  warmTimer = setTimeout(() => {
    if (closing || quick || !dock || dock.isDestroyed() || !warmClockEnabled()) return
    warmRequested = true
    dock.webContents.send('prewarm-quick')
  }, 1500)
  warmTimer.unref()
}

function attachQuick(panel) {
  quick = panel
  quick.on('blur', () => {
    if (quickOpen && !smoke && !modalOpen && !menuOpen) closeQuick()
  })
  quick.on('close', event => {
    if (!closing) {
      event.preventDefault()
      closeQuick()
    }
  })
  quick.webContents.on('before-input-event', (_, input) => {
    if (input.type === 'keyDown' && input.key === 'Escape' && !input.isAutoRepeat) {
      if (quickMode === 'volume' && soundPage === 'mixer') setSoundPage('output')
      else if (fromCenter) showQuick({ mode: 'controls', x: quickX })
      else closeQuick()
    }
  })
}

// Let Windows finish showing the transparent surface while the pointer is
// over the clock. Only the lean shell can paint an inert date grid here.
// No focus, input handling, weather requests or device readers.
function primeClock(enter) {
  if (!quick || quick.isDestroyed() || quickOpen || clockPrimed === enter) return
  if (enter) {
    if (!warmClockEnabled() || topTucked || modalOpen || quick.webContents.isLoading()) return
    quickMode = 'calendar'
    quickX = barBounds().width / 2
    quickFromDock = false
    positionQuick()
    clockPrimed = true
    quick.setIgnoreMouseEvents(true)
    quick.setOpacity(0)
    quick.showInactive()
    if (!quickToolsLoaded) quick.webContents.send('state', {
      quickOpen: false, primeCalendar: true, cityName: prefs.weatherCity?.name,
    })
  } else {
    quick.hide()
    if (!quickToolsLoaded) quick.webContents.send('state', { quickOpen: false })
    resetPrime()
  }
}

function resetPrime() {
  if (!clockPrimed) return
  clockPrimed = false
  quick.setIgnoreMouseEvents(false)
  quick.setOpacity(1)
}

// Keep the same native window and shared renderer. After using a tool, drop
// its JS module graph and GPU resources once, keeping the island's two panels hot.
// A click during navigation gets the latest snapshot on the new page's ready.
function retireQuickWhenIdle() {
  clearTimeout(quickIdleTimer)
  if (!quick || quickOpen || modalOpen || closing) return
  const panel = quick
  const warm = warmClockEnabled()
  if (!warm) primeClock(false)
  const shared = warm && panel.webContents.getOSProcessId() === dock.webContents.getOSProcessId()
  if (shared && !quickToolsLoaded) return
  quickIdleTimer = setTimeout(() => {
    if (panel !== quick || quickOpen || modalOpen || closing || panel.isDestroyed()) return
    if (clockPrimed || menuOpen || panel.webContents.isLoading()) return retireQuickWhenIdle()
    if (!shared || !warmClockEnabled()) return panel.destroy()
    quickToolsLoaded = false
    panel.webContents.reload()
  }, warm ? QUICK_IDLE_MS : 20000)
  quickIdleTimer.unref()
}

const hardwarePanels = ['controls', 'brightness', 'volume', 'battery']
const devicePanels = [...hardwarePanels, 'wifi', 'bluetooth']
function stopPanelReaders(mode) {
  if (mode === 'media') media.showDetails(false)
  if (mode === 'controls') hotspot.open(false)
  if (hardwarePanels.includes(mode)) hardware.open(null)
  if (devicePanels.includes(mode)) devices.open(null)
}

function closeQuick() {
  if (!quickOpen) return
  quickOpen = false
  fromCenter = false
  stopPanelReaders(quickMode)
  quick?.hide()
  retireQuickWhenIdle()
  windowWatch?.frame()
  send()
}

function positionQuick() {
  if (!quick || quick.isDestroyed()) return
  const a = barBounds()
  const rows = hardware.state.brightness?.items?.length || 2
  let desired =
    quickMode === 'brightness'
      ? Math.min(560, Math.max(208, 102 + rows * 112))
      : panelHeights[quickMode]
  if (quickMode === 'media' && media.state.source) {
    const { album, duration, percent } = media.state
    desired = 263 + (album ? 23 : 0) + (duration > 0 || percent ? 45 : 0)
  }
  if (quickMode === 'group') {
    const count = items.find(it => it.path === currentGroup)?.members?.length || 0
    desired = 138 + Math.min(4, Math.ceil(count / 4)) * 90
  }
  if (quickMode === 'folders' && folderPaths.length) desired = 85 + Math.min(6, Math.ceil(folderPaths.length / 2)) * 31
  if (quickMode === 'controls' && (devices.state.error || hotspot.state.error)) desired += 30
  if (quickMode === 'volume') {
    const audio = hardware.state.volume
    const list = soundPage === 'input' ? audio?.inputs : audio?.items
    // The output page includes a volume control. Keep one to five device rows visible.
    if (soundPage === 'input') desired -= 82
    desired += (Math.min(5, list?.length || 1) - 1) * 50
    if (soundPage === 'mixer') desired = 170 + Math.min(5, Math.max(1, audio?.sessions?.length || 0)) * 72
  }
  const power = hardware.state.battery
  if (quickMode === 'battery' && power) {
    if (!power.ac && power.minutes > 0) desired += 40
    if (!power.profile || power.saver) desired += 28
    if (power.error) desired += 44
  }
  const panelWidth = { folders: folderPaths.length > 1 ? 368 : 268, controls: 396 }[quickMode] || 372
  const width = Math.min(panelWidth, a.width)
  const height = Math.min(desired, monitor().workArea.height - 40)
  const x = a.x + Math.round(Math.max(0, Math.min(a.width - width, quickX - width / 2)))
  if (quickFromDock) {
    const area = monitor().workArea
    const g = geometry()
    const clamp = (v, low, high) => Math.max(low, Math.min(v, high))
    const dockX = prefs.position === 'left' ? area.x + g.thick + 8 : area.x + area.width - g.thick - width - 8
    const px = g.side ? dockX : a.x + quickX - width / 2
    const py = g.side ? g.y + g.h / 2 - height / 2 : area.y + area.height - g.thick - height - 8
    quick.setBounds({ x: Math.round(clamp(px,area.x,area.x+area.width-width)), y: Math.round(clamp(py,area.y,area.y+area.height-height)), width, height })
  } else quick.setBounds({ x, y: prefs.top ? a.y + a.height : monitor().workArea.y + 8, width, height })
}

function showQuick({ mode, x }, viaCenter = false, viaDock = false, switching = false) {
  if (!Object.hasOwn(panelHeights, mode) || !Number.isFinite(x)) return
  if (!switching && quickOpen && quick && !quick.isDestroyed() && quick.isVisible() && quickMode === mode && quickFromDock === viaDock) {
    return closeQuick()
  }
  clearTimeout(quickIdleTimer)
  clearTimeout(warmTimer)
  warmRequested = false
  if (quickOpen && quickMode !== mode) stopPanelReaders(quickMode)
  quickFromDock = viaDock
  fromCenter = viaCenter
  quickX = x
  quickMode = mode
  if (mode === 'volume') soundPage = 'output'
  quickOpen = true
  if (!quick || quick.isDestroyed()) attachQuick(create('quick'))
  if (mode === 'media') media.showDetails(true)
  if (mode === 'controls') hotspot.open(true)
  positionQuick()
  if (hardwarePanels.includes(mode)) hardware.open(mode)
  send([quick, topbar])
  resetPrime()
  quick.show()
  if (devicePanels.includes(mode)) devices.open(mode)
}

const cache = new Map()
const winset = new Set()
const sendState = require('./state.cjs').createSender()
const lower = s => s.toLowerCase()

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
    prefs.autoStart = startup.enabled()
    if (requested !== undefined && prefs.autoStart !== requested) {
      throw Error('Windows did not confirm the startup setting')
    }
  } catch (err) {
    log(err)
    try { prefs.autoStart = startup.enabled() } catch { prefs.autoStart = false }
    loginRevision++
    if (requested !== undefined) dialog.showErrorBox('Luma Dock', '未能确认开机自启更改，请检查 Windows 的启动应用设置。')
  }
}

function save() {
  try {
    fs.writeFileSync(file + '.tmp', JSON.stringify({ prefs, pins, folderPaths, shelfPaths }, null, 2))
    fs.renameSync(file + '.tmp', file)
    return true
  } catch (err) {
    log(err)
    dialog.showErrorBox('保存设置失败', err.message)
    return false
  }
}

function monitor() {
  if (prefs.display === 'primary') return screen.getPrimaryDisplay()
  return (
    screen.getAllDisplays().find(d => String(d.id) === prefs.display) || screen.getPrimaryDisplay()
  )
}

function geometry() {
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
  if (!smoke) reservation.sync(prefs.top ? monitor() : null)
  dockArea = geometry()
  topArea = barBounds()
  const { x, y, w, h } = dockArea
  dock.setBounds({ x, y, width: w, height: h })
  // Only an explicit preference change releases the bar. Moving a window over
  // it or entering fullscreen still uses the existing instant hide/show path.
  if (prefs.top) {
    topbar ??= create('finder')
    topbar.setBounds(topArea)
  } else if (topbar) {
    const old = topbar
    topbar = null
    old.destroy()
  }
  windowWatch?.frame()
  if (quickOpen) {
    if (!prefs.top && !quickFromDock && quickMode !== 'folders') closeQuick()
    else positionQuick()
  }
  if (topbar && !topTucked && !topbar.isVisible()) topbar.showInactive()
  send()
}

function send(windows = winset, ready = false) {
  if (closing) return
  const state = {
    prefs, loginRevision, updateFocus, updateInfo: updates.state, items, active, hidden, geo: dockArea,
    devices: devices.state, hardware: hardware.state, quickOpen, quickMode, soundPage,
    media: media.state, activeFolderShortcut, shelfPaths, deadline: utilities.deadline,
    currentGroup, folderPaths, fromCenter, hotspot: hotspot.state,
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
    width: normal ? 640 : kind === 'quick' ? 372 : 500,
    height: normal ? Math.min(730, monitor().workArea.height - 50) : kind === 'quick' ? panelHeights.calendar : 110,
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
    const previous = prefs.autoStart
    syncAutoStart()
    if (previous !== prefs.autoStart) { save(); send() }
  })
  if (!normal) win.setAlwaysOnTop(true, kind === 'quick' ? 'pop-up-menu' : 'floating')
  winset.add(win)
  win.on('closed', () => {
    winset.delete(win)
    if (normal) {
      settings = null
    } else if (kind === 'quick') {
      clearTimeout(quickIdleTimer)
      quick = null
      quickToolsLoaded = false
      clockPrimed = false
      if (quickOpen) stopPanelReaders(quickMode)
      quickOpen = false
      if (!closing) {
        send()
        scheduleWarmPanel()
      }
    } else if (!closing && (win === dock || win === topbar)) {
      app.quit()
    }
  })

  const wc = win.webContents
  wc.setWindowOpenHandler(({ url }) => {
    if (kind !== 'dock' || !warmRequested || closing || quick || !warmClockEnabled() ||
        url !== 'about:blank') return { action: 'deny' }
    warmRequested = false
    return { action: 'allow', overrideBrowserWindowOptions: windowOptions('quick') }
  })
  if (kind === 'dock') wc.on('did-create-window', panel => {
    if (closing || quick || !warmClockEnabled()) return panel.destroy()
    attachQuick(create('quick', undefined, panel))
  })
  wc.on('will-navigate', event => event.preventDefault())
  if (normal) wc.on('did-finish-load', () => win.show())

  let crashes = []
  wc.on('render-process-gone', (_, details) => {
    if (closing) return
    if (win === quick && quickMode === 'volume' && soundPage === 'input') closeQuick()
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
  enabled: () => app.isPackaged && !smoke && prefs.autoUpdates === true,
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
    { label: '添加应用或快捷方式…', click: add },
    {
      label: '自动隐藏',
      type: 'checkbox',
      checked: prefs.hide,
      click: () => change({ hide: !prefs.hide }),
    },
    {
      label: '显示顶部栏',
      type: 'checkbox',
      checked: prefs.top,
      click: () => change({ top: !prefs.top }),
    },
    { type: 'separator' },
    { label: '退出 Luma Dock', click: () => app.quit() },
  ])
}

function popup(menu) {
  menuOpen = true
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
  if (!obj || typeof obj !== 'object') return
  if (Object.keys(obj).some(key => Object.hasOwn(barStyle, key) && !validStyle(key, obj[key]))) {
    return
  }
  if (Object.hasOwn(obj, 'folderShortcut') && obj.folderShortcut !== 'off' && !folderShortcuts.includes(obj.folderShortcut)) return
  if (Object.hasOwn(obj, 'barLayout')) {
    if (!validBar(obj.barLayout)) return
    if (quickOpen) closeQuick()
  }
  if (
    obj.devicePack !== undefined &&
    !['original', 'tabler', 'solid', 'duotone', 'fluent'].includes(obj.devicePack)
  ) {
    return
  }
  if (
    obj.dockPack !== undefined &&
    !['original', 'aurora', 'porcelain', 'night', 'mono'].includes(obj.dockPack)
  ) {
    return
  }

  const warmed = warmClockEnabled()
  const watched = watchBrightness()
  for (const [k, v] of Object.entries(obj)) {
    if (Object.hasOwn(defaults, k) && typeof v === typeof defaults[k]) {
      prefs[k] = v
    }
  }
  if (warmed !== warmClockEnabled()) {
    if (quick && !quickOpen) retireQuickWhenIdle()
    scheduleWarmPanel()
  }
  if (!watched && watchBrightness()) hardware.run({ mode: 'brightness' })
  if (warmed !== warmClockEnabled() || 'islandMusic' in obj || 'top' in obj) syncMedia()
  if (Object.hasOwn(obj, 'folderShortcut')) registerFolderShortcut()
  if (typeof obj.autoUpdates === 'boolean') updates.configure()
  if (typeof obj.autoStart === 'boolean') syncAutoStart(obj.autoStart)

  const lightKeys = key =>
    Object.hasOwn(barStyle, key) ||
    key === 'barLayout' ||
    key === 'folderShortcut' ||
    key === 'devicePack' ||
    key === 'dockPack' ||
    key === 'autoUpdates' ||
    key === 'clickMotion' ||
    key === 'volumeFeedback' ||
    key === 'autoStart'

  if (Object.keys(obj).every(lightKeys)) {
    save()
    send()
    return
  }
  hidden = false
  save()
  rebuild()
  layout()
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

  for (const p of pins) {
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
    if (!item && prefs.showRunning && map.size < pins.length + 10) {
      item = { name: path.basename(w.path, '.exe'), path: w.path, wins: [], pinned: false }
      map.set(k, item)
    }
    if (item) item.wins.push({ hwnd: w.hwnd, title: w.title })
  }
  const next = await Promise.all([...map.values()].map(async p => ({ ...p, icon: await icon(p) })))
  if (id !== rev || closing) return
  const previous = items.length
  // Only the winning rebuild may retain icons. Drop exited/unpinned paths.
  cache.clear()
  for (const item of next) cache.set(item.path, item.icon)
  launchers = next
  items = model.dockItems(next)
  const changed = previous !== items.length
  if (quickOpen && quickMode === 'group') positionQuick()
  if (loaded && changed) layout()
  else if (loaded) send()
}

async function readWindows() {
  if (closing) return
  const [list, front] = await Promise.all([host.request('list'), host.request('foreground')])
  if (!closing && Array.isArray(list)) {
    const current = list.find(w => w.hwnd === front)
    const name = current?.path ? path.basename(current.path, '.exe') : '桌面'
    const prev = active
    active = pins.find(p => lower(p.path) === lower(current?.path || ''))?.name || name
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
    if (pins.length >= 24) {
      dialog.showMessageBox({ message: '已达到 24 个固定入口，请先移除不常用的应用。' })
      break
    }
    if (
      typeof p !== 'string' ||
      !path.isAbsolute(p) ||
      !fs.existsSync(p) ||
      pins.some(i => lower(i.path) === lower(p))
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
    pins.push({ path: p, name: path.parse(p).name, target })
  }
  save()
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
    { label: '打开分组', click: () => dockPanel('group', item.path) },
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
            click: () => storePins(model.normalize(pins.filter(v => v.path !== item.path))),
          }
        : { label: '固定到 Dock', click: () => pin([item.path]) },
      { type: 'separator' },
      { label: '添加应用…', click: add },
      { label: '设置…', click: preferences },
    ]),
  )
}

async function openSettingsLink(key) {
  if (typeof key !== 'string' || !Object.hasOwn(settingsLinks, key)) return false
  closeQuick()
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
    closeQuick()
    if (intercept('notifications')) return true
    return host.request(Number(require('node:os').release().split('.')[2]) >= 22000 ? 'notifications11' : 'notifications10')
  }
  if (key === 'trash') return dockPanel('trash')
  if (key === 'desktop') return host.request('minimize-all')
  if (key === 'menu') {
    closeQuick()
    return popup(mainMenu())
  }
  if (key === 'settings') return preferences()
  if (key === 'calendar') return showQuick({ mode:'calendar', x:screen.getCursorScreenPoint().x - barBounds().x }, false, true)
}

function intercept(action) {
  if (smoke) tested.push(action)
  return smoke
}

async function modal(operation) {
  if (modalOpen) return
  modalOpen = true
  try { return await operation() }
  finally {
    modalOpen = false
    if (quickOpen && !closing && quick && !quick.isDestroyed()) quick.focus()
    else retireQuickWhenIdle()
  }
}

async function pickPaths(title, type) {
  if (!quick || quick.isDestroyed() || closing) return
  const panel = quick
  const result = await modal(() => dialog.showOpenDialog(panel, {
    title, properties: [type, 'multiSelections'],
  }))
  if (!closing && quick === panel && !panel.isDestroyed() && result && !result.canceled) return result.filePaths
}

const utilities = require('./utilities.cjs').create({
  shell, host, intercept, notify: () => send(),
  error: message => dialog.showErrorBox('Luma Dock', message),
  confirm: (message, detail, action) => modal(async () => {
    if (smoke) return true
    const options = { type: 'warning', title: 'Luma Dock', message, detail,
      buttons: ['取消', action], defaultId: 0, cancelId: 0, noLink: true }
    const result = quickOpen ? await dialog.showMessageBox(quick, options) : await dialog.showMessageBox(options)
    return !closing && result.response === 1
  }),
})

function changeShelf(next) {
  if (next.length === shelfPaths.length && next.every((file, i) => file === shelfPaths[i])) return
  const previous = shelfPaths
  shelfPaths = next
  if (!save()) {
    shelfPaths = previous
    return '暂存架保存失败。'
  }
  send()
}

function addShelfPaths(paths) {
  if (!paths.length) return
  // Keep one extra entry to distinguish overflow from an exact fit.
  const next = mergePaths(shelfPaths, paths, SHELF_LIMIT + 1)
  const overflow = next.length > SHELF_LIMIT
  if (overflow) next.length = SHELF_LIMIT
  return changeShelf(next) || (overflow ? '暂存架最多容纳 ' + SHELF_LIMIT + ' 项，超出部分未添加。' : undefined)
}

async function shelfAction({ action, value }) {
  if (action === 'clear') return changeShelf([])
  if (action === 'remove') return changeShelf(shelfPaths.filter(p => p !== value))
  if (action === 'add' || action === 'folder') {
    const paths = await pickPaths('添加到暂存架', action === 'folder' ? 'openDirectory' : 'openFile')
    if (paths) return addShelfPaths(paths)
  }
  if (action === 'locate' && shelfPaths.includes(value)) {
    try {
      await fs.promises.access(value)
      if (!intercept('shelf:locate')) shell.showItemInFolder(value)
    } catch { return '原文件已移动或无法访问，可从暂存架移除。' }
  }
}

ipcMain.handle('shelf-drag', async (event, paths) => {
  const active = () => !closing && quickOpen && quickMode === 'shelf' && quick &&
    !quick.isDestroyed() && event.sender === quick.webContents
  if (!active() || !Array.isArray(paths) || !paths.length || paths.length > SHELF_LIMIT) return
  const snapshot = shelfPaths
  const files = await model.dragPaths(snapshot, paths, fs.promises.access)
  if (!active() || snapshot !== shelfPaths) return
  if (!files.length) return '所选项目已移动、删除或无法访问，请从暂存架移除。'
  if (intercept('shelf:drag:' + files.length)) return
  try {
    shelfDragIcon ??= nativeImage.createFromPath(path.join(__dirname, 'luma.png')).resize({ width: 36, height: 36 })
    // Windows runs its native drag loop here. Only the bar needs this cue.
    const bar = topbar?.webContents
    bar?.send('shelf-dragging', true)
    try {
      event.sender.startDrag({ files, file: files[0], icon: shelfDragIcon })
    } finally {
      if (bar && !bar.isDestroyed()) bar.send('shelf-dragging', false)
    }
  } catch (err) {
    log(err)
    return '无法拖出文件，请检查原文件是否仍然可用。'
  }
})

function dockPanel(mode, id) {
  const switching = mode === 'group' && id !== currentGroup
  currentGroup = id
  return showQuick({ mode, x: screen.getCursorScreenPoint().x - barBounds().x }, false, true, switching)
}

async function editDock(change) {
  return storePins(model.editPins(pins, change))
}

async function storePins(next) {
  if (next === pins) return false
  const previous = pins
  pins = next
  if (!save()) { pins = previous; return false }
  if (quickOpen && quickMode === 'group' && !pins.some(p => p.groupId === currentGroup)) closeQuick()
  await rebuild()
  return true
}

function setSoundPage(page) {
  soundPage = page
  hardware.open('volume', page)
  positionQuick()
  send()
}

function storeFolders(next) {
  const previous = folderPaths
  folderPaths = next
  if (!save()) {
    folderPaths = previous
    return { message: '文件夹列表保存失败。' }
  }
  positionQuick()
  send()
  return {}
}

function addFolders(paths) {
  const next = mergePaths(folderPaths, paths)
  const added = next.length - folderPaths.length
  if (!added) return { message: '所选文件夹已在列表中。' }
  const result = storeFolders(next)
  return result.message ? result : { added }
}

async function folderAction(arg) {
  if (arg?.action === 'add') {
    const paths = await pickPaths('添加常用文件夹', 'openDirectory')
    if (!paths) return {}
    return addFolders(paths)
  }
  if (!folderPaths.includes(arg?.path)) return {}
  if (arg.action === 'remove') return storeFolders(folderPaths.filter(p => p !== arg.path))
  if (arg.action === 'open') {
    try {
      if (!(await fs.promises.stat(arg.path)).isDirectory()) throw Error()
      if (await shell.openPath(arg.path)) throw Error()
      if (quickOpen && quickMode === 'folders') closeQuick()
    } catch {
      return { message:'无法打开该文件夹，请检查路径、访问权限或网络连接。' }
    }
  }
  return {}
}

ipcMain.handle('dock', async (event, cmd, arg) => {
  const sender = [...winset].find(w => w.webContents === event.sender)
  if (closing || !sender) return
  const item = items.find(p => p.path === arg) || launchers.find(p => p.path === arg)
  const inPanel = mode => event.sender === quick?.webContents && quickOpen && quickMode === mode
  switch (cmd) {
    case 'file-hover':
      if (sender === topbar && ['folders', 'shelf'].includes(arg?.mode) && !(quickOpen && quickMode === arg.mode)) {
        showQuick(arg)
      }
      break
    case 'folders-drop':
      if (Array.isArray(arg) && arg.length && (sender === topbar || inPanel('folders'))) {
        const paths = await model.droppedFolders(arg, fs.promises.stat)
        // Merge only after validation so a concurrent add/remove isn't lost.
        if (closing) return
        if (!paths.length) return { message: '请拖入可访问的文件夹。' }
        const result = addFolders(paths)
        if (result.added) result.message = '已收藏 ' + result.added + ' 个文件夹'
        return result
      }
      break
    case 'shelf-drop':
      if (Array.isArray(arg) && (event.sender === topbar?.webContents || inPanel('shelf'))) {
        const message = addShelfPaths(arg)
        if (message && event.sender === topbar?.webContents && !smoke) {
          await modal(() => dialog.showMessageBox({ type: 'info', title: '文件暂存架', message }))
        }
        return message
      }
      break
    case 'shelf':
      if (inPanel('shelf') && arg) return shelfAction(arg)
      break
    case 'power':
      if (inPanel('power') && arg) {
        const ok = await utilities.power(arg)
        if (ok && !['cancel', 'schedule'].includes(arg.action) && inPanel('power') && !smoke) closeQuick()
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
        return editDock({ ...arg, target: currentGroup })
      }
      break
    case 'combine':
      if (event.sender === dock?.webContents && Array.isArray(arg)) return editDock({ action: 'combine', source: arg[0], target: arg[1] })
      break
    case 'island-cover':
      if (event.sender !== topbar?.webContents || !warmClockEnabled() || !prefs.islandMusic || topTucked) return null
      // Return only the small tile to the requesting bar. Cover bytes never
      // enter a state snapshot or a periodic broadcast.
      return require('./island-art.cjs').thumbnail(nativeImage, await media.cover(arg))
    case 'media-cover':
      if (quickOpen && quickMode === 'media' && event.sender === quick?.webContents) return media.cover(arg)
      return null
    case 'media':
      if (arg?.action === 'seek' && !(quickOpen && quickMode === 'media' && event.sender === quick?.webContents)) return false
      if (event.sender === topbar?.webContents || (quickOpen && quickMode === 'media' && event.sender === quick?.webContents)) {
        return media.control(arg?.action, arg?.source, arg)
      }
      return false
    case 'folder-shortcut':
      if (quickOpen && quickMode === 'folders' && event.sender === quick?.webContents) return folderAction(arg)
      break
    case 'weather-search':
    case 'weather-day':
    case 'weather-week':
    case 'weather-city':
    case 'weather-source': {
      if (event.sender !== quick?.webContents || !quickOpen || quickMode !== 'calendar') return
      if (cmd === 'weather-search') return weather.search(arg)
      if (cmd === 'weather-week') return weather.week(prefs.weatherCity)
      if (cmd === 'weather-day') return weather.day(prefs.weatherCity, arg)
      if (cmd === 'weather-source') return shell.openExternal('https://open-meteo.com/')
      if (!weatherService.validCity(arg)) return false
      prefs.weatherCity = { name:arg.name, region:String(arg.region || '').slice(0,160),
        lat:arg.lat, lon:arg.lon, zone:String(arg.zone || 'UTC').slice(0,80) }
      save()
      send()
      return true
    }
    case 'prime-clock':
      if (sender === topbar && typeof arg === 'boolean') primeClock(arg)
      return
    case 'open-update':
      if (sender !== topbar || !updates.state.progress?.stats) return false
      closeQuick()
      ++updateFocus
      preferences()
      send([settings])
      return true
    case 'quick':
      if (event.sender === topbar?.webContents) return showQuick(arg)
      break
    case 'center-page':
      if (!quickOpen || quick?.webContents !== event.sender) return false
      if (arg === 'controls' && fromCenter) return showQuick({ mode: arg, x: quickX })
      if (quickMode !== 'controls' || !['wifi', 'bluetooth', 'brightness', 'volume', 'battery'].includes(arg)) return false
      return showQuick({ mode: arg, x: quickX }, true)
    case 'sound-page':
      if (!quickOpen || quickMode !== 'volume' || quick?.webContents !== event.sender) return false
      if (!['output', 'input', 'mixer'].includes(arg)) return false
      if (arg !== soundPage) setSoundPage(arg)
      return true
    case 'hotspot':
      if (!quickOpen || quickMode !== 'controls' || quick?.webContents !== event.sender || typeof arg !== 'boolean') return false
      if (smoke) { tested.push('hotspot:' + arg); return false }
      return hotspot.set(arg)
    case 'center-action':
      if (!quickOpen || quickMode !== 'controls' || quick?.webContents !== event.sender) return false
      if (!['screenshot', 'calculator', 'desktop', 'settings', 'windows-settings', 'hotspot-settings'].includes(arg)) return false
      if (smoke) { tested.push('shortcut:' + arg); return true }
      closeQuick()
      try {
        if (arg === 'calculator') return await open(path.join(process.env.SystemRoot, 'System32', 'calc.exe'))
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
      if (!quickOpen || quick?.webContents !== event.sender || arg?.mode !== quickMode) {
        return { items: [], error: '请重新打开面板' }
      }
      return connections.run(arg)
    case 'dismiss':
      return closeQuick()
    case 'watch-input':
      if (!quickOpen || quickMode !== 'volume' || soundPage !== 'input' ||
          quick?.webContents !== event.sender || !quick.isVisible()) return false
      return hardware.watchInput(arg)
    case 'hardware':
      if (!quickOpen || quick?.webContents !== event.sender || arg?.mode !== quickMode) {
        return false
      }
      if (smoke && arg.action !== 'list') tested.push(arg.mode + ':' + arg.action)
      return hardware.run(arg)
    case 'device':
      if (event.sender === topbar?.webContents || event.sender === quick?.webContents) {
        if (smoke) tested.push(arg.key === 'brightness' && arg.delta !== undefined ? 'brightness:adjust:' + arg.delta : arg.key)
        if (arg.key === 'brightness') {
          if (arg.delta !== undefined) {
            return hardware.run({ mode: 'brightness', action: 'adjust', delta: arg.delta })
          }
          return hardware.run({
            mode: 'brightness',
            action: 'set',
            id: hardware.primary()?.id,
            value: arg.value,
          })
        }
        return devices.set(arg)
      }
      break
    case 'refresh':
      devices.read()
      break
    case 'warm-ready':
      if (sender !== quick || dock.isDestroyed()) return
      dock.webContents.send('prewarm-quick', 'attach')
      send([sender], true)
      break
    case 'ready':
      // Only the full quick app (including an early-click fallback) sends
      // 'ready'. The shared island shell identifies itself via 'warm-ready'.
      if (sender === quick) {
        quickToolsLoaded = true
        if (!quickOpen) retireQuickWhenIdle()
      }
      send([sender], true)
      break
    case 'dock-started':
      if (sender === dock) {
        confirmStartup()
        scheduleWarmPanel()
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
      return add()
    case 'drop':
      return pin(arg)
    case 'menu':
      return context(item)
    case 'hover':
      hover = !!arg
      break
    case 'open':
      if (item) {
        if (item.members) return dockPanel('group', item.path)
        if (inPanel('group')) {
          if (intercept('group:open')) return true
          closeQuick()
        }
        if (item.wins.length > 1) return context(item)
        if (item.wins.length) {
          const target = item.wins[0].hwnd
          if (prefs.minimize) {
            const g = geometry()
            const axis = (g.side ? g.h : g.w) / 2 - g.span / 2 + 19 + (items.findIndex(it => it === item || it.members?.includes(item)) + 0.5) * g.step
            const x = g.side
              ? prefs.position === 'left'
                ? 8 + g.thick / 2
                : g.w - 8 - g.thick / 2
              : axis
            const y = g.side ? axis : g.h - 8 - g.thick / 2
            const hwnd = dock.getNativeWindowHandle().readBigUInt64LE().toString()
            const scale = monitor().scaleFactor
            return host.request(
              ['animate', target, hwnd, Math.round(x * scale), Math.round(y * scale)].join(' '),
            )
          }
          return host.request('toggle ' + target)
        }
        return open(item)
      }
      break
    case 'toggle':
      if (windows.some(w => w.hwnd === arg)) return host.request('toggle ' + arg)
      break
    case 'move':
      if (event.sender === dock?.webContents && Array.isArray(arg)) return editDock({ action: 'move', source: arg[0], target: arg[1] })
      break
    case 'unpreview':
      return host.request('unpreview')
    case 'preview': {
      if (!prefs.preview || !windows.some(w => w.hwnd === arg.hwnd)) return false
      const hwnd = dock.getNativeWindowHandle().readBigUInt64LE().toString()
      const scale = monitor().scaleFactor
      return host.request(
        ['preview', arg.hwnd, hwnd, ...arg.rect.map(n => Math.round(n * scale))].join(' '),
      )
    }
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
  } else if (!quickOpen && !menuOpen) {
    overlap = false
    full = false
  }
}

let lastInside = 0
let ignored = false
let dockArea, topArea, pointerTimer

function passthrough() {
  if (closing || !loaded) return
  // Use the actual layout until the next display, settings or item change.
  const g = dockArea
  const pos = screen.getCursorScreenPoint()
  const x = pos.x - g.x
  const y = pos.y - g.y
  const a = topArea
  const inBar = pos.x >= a.x && pos.x < a.x + a.width && pos.y >= a.y && pos.y < a.y + a.height
  if (!inBar || !overlap) revealAt = 0
  else if (!revealAt && pos.y < a.y + 2) revealAt = Date.now() + 400

  const tuck =
    !quickOpen && !menuOpen && !smoke && (full || (overlap && (!revealAt || Date.now() < revealAt)))
  if (tuck !== topTucked) {
    topTucked = tuck
    syncMedia()
    if (tuck) {
      primeClock(false)
      topbar?.hide()
    } else topbar?.showInactive()
  }

  const distance = g.side ? (prefs.position === 'left' ? x : g.w - x) : g.h - y
  const axis = g.side ? y : x
  const inside =
    Math.abs(axis - (g.side ? g.h : g.w) / 2) <= g.span / 2 + 2 &&
    distance >= 0 &&
    distance <= (hover ? g.depth : hidden ? 3 : g.thick + 8)

  if (inside || menuOpen) lastInside = Date.now()
  if (!inside && hover && !menuOpen) {
    hover = false
    host.request('unpreview')
  }
  const hide = (prefs.hide || full) && Date.now() - lastInside > 650
  if (hide !== hidden) {
    hidden = hide
    send()
    if (hide) host.request('unpreview')
  }
  if (ignored === inside) {
    ignored = !inside
    dock.setIgnoreMouseEvents(ignored, { forward: true })
  }
}

async function start() {
  Menu.setApplicationMenu(null)
  if (fs.existsSync(file)) {
    try {
      const saved = JSON.parse(fs.readFileSync(file, 'utf8'))
      if (Array.isArray(saved.pins) && saved.pins.every(p => typeof p?.path === 'string')) {
        pins = model.normalize(saved.pins)
      }
      prefs = { ...defaults, ...saved.prefs }
      if (Array.isArray(saved.shelfPaths)) shelfPaths = mergePaths([], saved.shelfPaths, SHELF_LIMIT)
      if (Array.isArray(saved.folderPaths)) folderPaths = mergePaths([], saved.folderPaths)
      if (!validBar(prefs.barLayout)) {
        const layout = prefs.barLayout
        const oldMusic = model.migrateBar(layout)
        prefs.barLayout = validBar(layout) ? layout : barLayout
        if (typeof saved.prefs?.islandMusic !== 'boolean') prefs.islandMusic = oldMusic === true
      }
      for (const key in barStyle) {
        if (!validStyle(key, prefs[key])) prefs[key] = barStyle[key]
      }
    } catch (err) {
      log(err)
    }
  }
  if (!smoke && app.isPackaged) {
    try {
      const paths = await host.request('login-paths')
      if (paths) startup.migrate(paths)
    } catch (err) { log(err) }
    const previous = prefs.autoStart
    syncAutoStart()
    if (previous !== prefs.autoStart) save()
  }

  await rebuild()
  dock = create('dock')
  if (prefs.folderShortcut !== 'off' && !folderShortcuts.includes(prefs.folderShortcut)) prefs.folderShortcut = defaults.folderShortcut
  registerFolderShortcut()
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

  pointerTimer = setInterval(passthrough, 50)
  windowWatch = host.watch({ readFrame, readList: readWindows, wake: refreshDevices })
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
      getQuick: () => quick,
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
  utilities.resume()
  windowWatch.refresh()
  media.refresh()
  refreshDevices()
}

function refreshDevices() {
  if (closing) return
  devices.read()
  if (watchBrightness() || (quickOpen && ['brightness', 'controls'].includes(quickMode))) hardware.run({ mode: 'brightness' })
}

app.on('before-quit', () => {
  closing = true
  utilities.stop()
  if (windowWatch) {
    powerMonitor.off('resume', resume)
    powerMonitor.off('unlock-screen', resume)
    windowWatch.stop()
  }
  clearInterval(pointerTimer)
  clearTimeout(quickIdleTimer)
  clearTimeout(warmTimer)
  if (activeFolderShortcut) globalShortcut.unregister(activeFolderShortcut)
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
