const { dialog, globalShortcut, nativeImage, screen, shell } = require('electron')
const fs = require('node:fs')
const path = require('node:path')
const model = require('./dock-model.cjs')
const { mergePaths, SHELF_LIMIT } = model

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
const hardwarePanels = ['controls', 'brightness', 'volume', 'battery']
const devicePanels = [...hardwarePanels, 'wifi', 'bluetooth']

// This controller owns the shared popup and every timer tied to its lifetime.
// Read live UI references after awaits and timers (the top bar can be replaced).
function create({ ui, store, hardware, devices, media, hotspot, smoke, intercept, log,
  createWindow, refreshFrame, barBounds, monitor, geometry, send }) {
  let quick = null
  let quickOpen = false
  let quickFrame = 0
  let quickIdleTimer, warmTimer, surfaceTimer
  let clockPrimed = false
  let warmRequested = false
  // Only a panel which has actually loaded secondary views needs an idle reset.
  const QUICK_IDLE_MS = 25000
  let quickToolsLoaded = false
  let quickMode = 'controls'
  let fileHoverTimer, folderPreview = null
  let soundPage = 'output'
  let quickFromDock = false
  let quickX = 0
  let fromCenter = false
  let currentGroup
  let modalOpen = false
  let shelfDragIcon
  let activeFolderShortcut = null

  function registerFolderShortcut() {
    if (activeFolderShortcut) globalShortcut.unregister(activeFolderShortcut)
    activeFolderShortcut = null
    if (smoke || store.prefs.folderShortcut === 'off') return
    const key = store.prefs.folderShortcut
    if (globalShortcut.register(key, () => {
      if (!ui.closing && !modalOpen) showQuick({ mode: 'folders', x: barBounds().width / 2 })
    })) activeFolderShortcut = key
  }

  // A same-site child shares the Dock renderer, without a separate idle Chromium
  // process. It subscribes to state but mounts no view until quickOpen becomes true.
  function warmClockEnabled() {
    return store.prefs.top && store.prefs.centerClock && store.prefs.clockStatus && !store.prefs.barLayout.hidden.includes('calendar')
  }

  function scheduleWarmPanel() {
    clearTimeout(warmTimer)
    warmRequested = false
    if (ui.closing || !ui.loaded || !warmClockEnabled() || quick) return
    warmTimer = setTimeout(() => {
      if (ui.closing || quick || !ui.dock || ui.dock.isDestroyed() || !warmClockEnabled()) return
      warmRequested = true
      ui.dock.webContents.send('prewarm-quick')
    }, 1500)
    warmTimer.unref()
  }

  function attachQuick(panel) {
    quick = panel
    quick.on('closed', () => {
      clearTimeout(fileHoverTimer)
      folderPreview = null
      clearTimeout(quickIdleTimer)
      clearTimeout(surfaceTimer)
      quick = null
      quickToolsLoaded = false
      clockPrimed = false
      if (quickOpen) stopPanelReaders(quickMode)
      quickOpen = false
      if (!ui.closing) {
        send()
        scheduleWarmPanel()
      }
    })
    quick.on('blur', () => {
      if (quickOpen && !smoke && !modalOpen && !ui.menuOpen && !folderPreview) closeQuick()
    })
    quick.on('close', event => {
      if (!ui.closing) {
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

  // Keep the shared document hot, but don't retain a panel-sized backing
  // surface while hidden. Allow rapid open/close and icon crossings to settle.
  function parkQuick() {
    const panel = quick
    clearTimeout(surfaceTimer)
    surfaceTimer = setTimeout(() => {
      if (ui.closing || panel !== quick || panel.isDestroyed() || quickOpen || clockPrimed || panel.isVisible()) return
      panel.setContentSize(1, 1)
    }, 1500)
    surfaceTimer.unref()
  }

  // Let Windows finish showing the transparent surface while the pointer is
  // over the clock. Only the lean shell can paint an inert date grid here.
  // No focus, input handling, weather requests or device readers.
  function primeClock(enter) {
    if (!quick || quick.isDestroyed() || quickOpen || clockPrimed === enter) return
    if (enter) {
      if (!warmClockEnabled() || ui.topTucked || modalOpen || quick.webContents.isLoading()) return
      quickMode = 'calendar'
      quickX = barBounds().width / 2
      quickFromDock = false
      positionQuick()
      clockPrimed = true
      quick.setIgnoreMouseEvents(true)
      quick.setOpacity(0)
      quick.showInactive()
      if (!quickToolsLoaded) quick.webContents.send('state', {
        quickOpen: false, primeCalendar: true, cityName: store.prefs.weatherCity?.name,
      })
    } else {
      quick.hide()
      if (!quickToolsLoaded) quick.webContents.send('state', { quickOpen: false })
      resetPrime()
      parkQuick()
    }
  }

  function resetPrime() {
    if (!clockPrimed) return
    clockPrimed = false
    quick.setIgnoreMouseEvents(false)
  }

  function painted(frame) {
    // A close or a newer click invalidates a delayed renderer response.
    if (!quickOpen || frame !== quickFrame || ui.closing || !quick || quick.isDestroyed()) return
    quick.setOpacity(1)
  }

  // Keep the same native window and shared renderer. After using a tool, drop
  // its JS module graph and GPU resources once, keeping the island's two panels hot.
  // A click during navigation gets the latest snapshot on the new page's ready.
  function retireQuickWhenIdle() {
    clearTimeout(quickIdleTimer)
    if (!quick || quickOpen || modalOpen || ui.closing) return
    const panel = quick
    const warm = warmClockEnabled()
    if (!warm) primeClock(false)
    const shared = warm && ui.dock && !ui.dock.isDestroyed() &&
      panel.webContents.getOSProcessId() === ui.dock.webContents.getOSProcessId()
    if (shared && !quickToolsLoaded) return
    quickIdleTimer = setTimeout(() => {
      if (panel !== quick || quickOpen || modalOpen || ui.closing || panel.isDestroyed()) return
      if (clockPrimed || ui.menuOpen || panel.webContents.isLoading()) return retireQuickWhenIdle()
      if (!shared || !warmClockEnabled()) return panel.destroy()
      quickToolsLoaded = false
      panel.webContents.reload()
    }, warm ? QUICK_IDLE_MS : 20000)
    quickIdleTimer.unref()
  }

  function bindDock(wc, options) {
    wc.setWindowOpenHandler(({ url }) => {
      if (url !== 'about:blank' || !warmRequested || ui.closing || quick || !warmClockEnabled()) {
        return { action: 'deny' }
      }
      warmRequested = false
      return { action: 'allow', overrideBrowserWindowOptions: options() }
    })
    wc.on('did-create-window', panel => {
      if (ui.closing || quick || !warmClockEnabled()) return panel.destroy()
      attachQuick(createWindow(panel))
    })
  }

  function toolsReady() {
    quickToolsLoaded = true
    if (!quickOpen) retireQuickWhenIdle()
  }

  function syncWarm() {
    if (quick && !quickOpen) retireQuickWhenIdle()
    scheduleWarmPanel()
  }

  function layout() {
    if (!quickOpen) return
    if (!store.prefs.top && !quickFromDock && quickMode !== 'folders') closeQuick()
    else positionQuick()
  }

  function stopPanelReaders(mode) {
    if (mode === 'media') media.showDetails(false)
    if (mode === 'controls') hotspot.open(false)
    if (hardwarePanels.includes(mode)) hardware.open(null)
    if (devicePanels.includes(mode)) devices.open(null)
  }

  function closeQuick() {
    clearTimeout(fileHoverTimer)
    folderPreview = null
    if (!quickOpen) return
    quickOpen = false
    fromCenter = false
    stopPanelReaders(quickMode)
    quick?.hide()
    if (quick) parkQuick()
    retireQuickWhenIdle()
    refreshFrame()
    send()
  }

  function positionQuick() {
    if (!quick || quick.isDestroyed()) return
    clearTimeout(surfaceTimer)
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
      const count = ui.items.find(it => it.path === currentGroup)?.members?.length || 0
      desired = 138 + Math.min(4, Math.ceil(count / 4)) * 90
    }
    if (quickMode === 'folders' && store.folderPaths.length) {
      const rows = Math.min(6, Math.ceil(store.folderPaths.length / 2))
      // Drag previews include a parent directory per row and room for a wrapped path.
      desired = folderPreview ? 101 + rows * 46 : 85 + rows * 31
    }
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
    const panelWidth = { folders: store.folderPaths.length > 1 ? 368 : 268, controls: 396 }[quickMode] || 372
    const width = Math.min(panelWidth, a.width)
    const height = Math.min(desired, monitor().workArea.height - 40)
    const x = a.x + Math.round(Math.max(0, Math.min(a.width - width, quickX - width / 2)))
    if (quickFromDock) {
      const area = monitor().workArea
      const g = geometry()
      const clamp = (v, low, high) => Math.max(low, Math.min(v, high))
      const dockX = store.prefs.position === 'left' ? area.x + g.thick + 8 : area.x + area.width - g.thick - width - 8
      const px = g.side ? dockX : a.x + quickX - width / 2
      const py = g.side ? g.y + g.h / 2 - height / 2 : area.y + area.height - g.thick - height - 8
      quick.setBounds({ x: Math.round(clamp(px,area.x,area.x+area.width-width)), y: Math.round(clamp(py,area.y,area.y+area.height-height)), width, height })
    } else quick.setBounds({ x, y: store.prefs.top ? a.y + a.height : monitor().workArea.y + 8, width, height })
  }

  // A drag can cross the gap between the bar and the panel in either order.
  // Only a temporary preview is dismissed on leave, never a clicked folder list.
  function fileHover(sender, target) {
    if (folderPreview?.checking) return
    if (sender === quick && folderPreview) {
      if (typeof target !== 'boolean') return
      folderPreview.panel = target === true
    } else if (sender === ui.topbar) {
      if (target !== null && (!['folders', 'shelf'].includes(target?.mode) || !Number.isFinite(target.x))) return
      if (folderPreview) folderPreview.icon = target?.mode === 'folders'
    } else return
    clearTimeout(fileHoverTimer)
    if (folderPreview && (folderPreview.icon || folderPreview.panel)) return
    const mode = target?.mode
    if (sender === ui.topbar && mode) {
      if (quickOpen && quickMode === mode) return
      fileHoverTimer = setTimeout(() => {
        if (ui.closing || modalOpen || !store.prefs.top || sender !== ui.topbar) return
        showQuick(target, { preview: mode === 'folders' })
      }, mode === 'folders' ? 220 : 360)
    } else if (folderPreview) {
      fileHoverTimer = setTimeout(() => {
        if (!folderPreview || ui.closing) return
        if (folderPreview.shelfX != null) showQuick({ mode: 'shelf', x: folderPreview.shelfX }, { passive: true })
        else closeQuick()
      }, 300)
    }
  }

  function showQuick({ mode, x }, { viaCenter = false, viaDock = false, switching = false, preview = false, passive = false } = {}) {
    if (!Object.hasOwn(panelHeights, mode) || !Number.isFinite(x)) return
    clearTimeout(fileHoverTimer)
    if (!switching && quickOpen && quick && !quick.isDestroyed() && quick.isVisible() && quickMode === mode && quickFromDock === viaDock) {
      return closeQuick()
    }
    clearTimeout(quickIdleTimer)
    clearTimeout(warmTimer)
    warmRequested = false
    if (quickOpen && quickMode !== mode) stopPanelReaders(quickMode)
    folderPreview = preview ? { icon: true, panel: false, shelfX: quickOpen && quickMode === 'shelf' ? quickX : null } : null
    quickFromDock = viaDock
    fromCenter = viaCenter
    quickX = x
    quickMode = mode
    if (mode === 'volume') soundPage = 'output'
    quickOpen = true
    if (!quick || quick.isDestroyed()) attachQuick(createWindow())
    // Windows can reuse the last composited image even after React unmounts.
    // Mask it before moving or resizing the popup, including live switches.
    ++quickFrame
    quick.setOpacity(0)
    if (mode === 'media') media.showDetails(true)
    if (mode === 'controls') hotspot.open(true)
    positionQuick()
    if (hardwarePanels.includes(mode)) hardware.open(mode)
    send([quick, ui.topbar])
    resetPrime()
    if (preview || passive) quick.showInactive()
    else quick.show()
    if (devicePanels.includes(mode)) devices.open(mode)
  }

  function dockPanel(mode, id) {
    const switching = mode === 'group' && id !== currentGroup
    currentGroup = id
    return showQuick({ mode, x: screen.getCursorScreenPoint().x - barBounds().x }, { viaDock: true, switching })
  }

  function centerPage(arg) {
    if (arg === 'controls' && fromCenter) return showQuick({ mode: arg, x: quickX })
    if (quickMode !== 'controls' || !['wifi', 'bluetooth', 'brightness', 'volume', 'battery'].includes(arg)) return false
    return showQuick({ mode: arg, x: quickX }, { viaCenter: true })
  }

  function setSoundPage(page) {
    soundPage = page
    hardware.open('volume', page)
    positionQuick()
    send()
  }

  function applyDevice(arg) {
    if (smoke) intercept(arg.key === 'brightness' && arg.delta !== undefined ? 'brightness:adjust:' + arg.delta : arg.key)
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

  function changeSoundPage(arg) {
    if (!['output', 'input', 'mixer'].includes(arg)) return false
    if (arg !== soundPage) setSoundPage(arg)
    return true
  }

  async function modal(operation) {
    if (modalOpen) return
    modalOpen = true
    try { return await operation() }
    finally {
      modalOpen = false
      if (quickOpen && !ui.closing && quick && !quick.isDestroyed()) quick.focus()
      else retireQuickWhenIdle()
    }
  }

  async function pickPaths(title, type) {
    if (!quick || quick.isDestroyed() || ui.closing) return
    const panel = quick
    const result = await modal(() => dialog.showOpenDialog(panel, {
      title, properties: [type, 'multiSelections'],
    }))
    if (!ui.closing && quick === panel && !panel.isDestroyed() && result && !result.canceled) return result.filePaths
  }

  function changeShelf(next) {
    if (next.length === store.shelfPaths.length && next.every((file, i) => file === store.shelfPaths[i])) return
    if (!store.replaceShelf(next)) return '暂存架保存失败。'
    send()
  }

  function addShelfPaths(paths) {
    if (!paths.length) return
    // Keep one extra entry to distinguish overflow from an exact fit.
    const next = mergePaths(store.shelfPaths, paths, SHELF_LIMIT + 1)
    const overflow = next.length > SHELF_LIMIT
    if (overflow) next.length = SHELF_LIMIT
    return changeShelf(next) || (overflow ? '暂存架最多容纳 ' + SHELF_LIMIT + ' 项，超出部分未添加。' : undefined)
  }

  async function shelfAction({ action, value }) {
    if (action === 'clear') return changeShelf([])
    if (action === 'remove') return changeShelf(store.shelfPaths.filter(p => p !== value))
    if (action === 'add' || action === 'folder') {
      const paths = await pickPaths('添加到暂存架', action === 'folder' ? 'openDirectory' : 'openFile')
      if (paths) return addShelfPaths(paths)
    }
    if (action === 'locate' && store.shelfPaths.includes(value)) {
      try {
        await fs.promises.access(value)
        if (!intercept('shelf:locate')) shell.showItemInFolder(value)
      } catch { return '原文件已移动或无法访问，可从暂存架移除。' }
    }
  }

  async function dragShelf(event, paths) {
    const active = () => !ui.closing && quickOpen && quickMode === 'shelf' && quick &&
      !quick.isDestroyed() && event.sender === quick.webContents
    if (!active() || !Array.isArray(paths) || !paths.length || paths.length > SHELF_LIMIT) return
    const snapshot = store.shelfPaths
    const files = await model.dragPaths(snapshot, paths, fs.promises.access)
    if (!active() || snapshot !== store.shelfPaths) return
    if (!files.length) return '暂时无法访问，请重试或移除失效项目。'
    if (intercept('shelf:drag:' + files.length)) return
    try {
      shelfDragIcon ??= nativeImage.createFromPath(path.join(__dirname, 'luma.png')).resize({ width: 36, height: 36 })
      // Windows runs its native drag loop here. Only the bar needs this cue.
      const bar = ui.topbar?.webContents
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
  }

  function storeFolders(next) {
    if (!store.replaceFolders(next)) return { message: '文件夹列表保存失败。' }
    positionQuick()
    send()
    return {}
  }

  function addFolders(paths) {
    const next = mergePaths(store.folderPaths, paths)
    const added = next.length - store.folderPaths.length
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
    if (!store.folderPaths.includes(arg?.path)) return {}
    if (arg.action === 'remove') return storeFolders(store.folderPaths.filter(p => p !== arg.path))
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

  async function dropFolders(arg, fromPanel) {
    // A panel drop owns the preview until the renderer has shown its
    // result. A late bar leave must not resume the 300 ms crossing timer.
    const preview = fromPanel && folderPreview
    if (preview) {
      if (preview.checking) return
      clearTimeout(fileHoverTimer)
      preview.icon = false
      preview.panel = true
      preview.checking = true
    }
    let paths
    try { paths = await model.droppedFolders(arg, fs.promises.stat) }
    finally { if (preview) preview.checking = false }
    // Merge only after validation so a concurrent add/remove isn't lost.
    if (ui.closing) return
    if (!paths.length) return { message: '请拖入可访问的文件夹。' }
    const result = addFolders(paths)
    if (result.added) result.message = '已收藏 ' + result.added + ' 个文件夹'
    return result
  }

  function stop() {
    if (activeFolderShortcut) globalShortcut.unregister(activeFolderShortcut)
    clearTimeout(fileHoverTimer)
    clearTimeout(quickIdleTimer)
    clearTimeout(surfaceTimer)
    clearTimeout(warmTimer)
  }

  return {
    get window() { return quick },
    get open() { return quickOpen },
    get mode() { return quickMode },
    get currentGroup() { return currentGroup },
    get soundPage() { return soundPage },
    is: mode => quickOpen && quickMode === mode,
    snapshot: () => ({ quickOpen, quickMode, quickFrame, soundPage, currentGroup, folderPreview, fromCenter, activeFolderShortcut }),
    painted,
    show: showQuick, close: closeQuick, position: positionQuick, fromDock: dockPanel,
    registerFolderShortcut, bindDock, layout, toolsReady, warmClockEnabled, scheduleWarmPanel, syncWarm, primeClock, stop,
    modal, centerPage, applyDevice, changeSoundPage, fileHover, dropFolders, folderAction, addShelfPaths, shelfAction, dragShelf,
  }
}

module.exports = { create }
