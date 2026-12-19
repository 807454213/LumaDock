const fs = require('node:fs')
const model = require('./dock-model.cjs')
const { mergePaths, SHELF_LIMIT } = model
const barLayout = require('./bar-layout.json')
const barKeys = [...barLayout.left, ...barLayout.right]
const barStyle = require('./bar-style.json')
const islandThemes = require('./island-themes.json')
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

// One store per profile. The serialized object keeps the original dock.json
// shape, including unrecognized preference fields from older installations.
function create({ file, initialPins, log, showError }) {
  const data = { prefs: { ...defaults }, pins: initialPins, folderPaths: [], shelfPaths: [] }

  function load() {
    if (!fs.existsSync(file)) return
    try {
      const saved = JSON.parse(fs.readFileSync(file, 'utf8'))
      if (Array.isArray(saved.pins) && saved.pins.every(p => typeof p?.path === 'string')) {
        data.pins = model.normalize(saved.pins)
      }
      const prefs = { ...defaults, ...saved.prefs }
      data.prefs = prefs
      if (Array.isArray(saved.shelfPaths)) data.shelfPaths = mergePaths([], saved.shelfPaths, SHELF_LIMIT)
      if (Array.isArray(saved.folderPaths)) data.folderPaths = mergePaths([], saved.folderPaths)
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

  function normalizeShortcut() {
    const { prefs } = data
    if (prefs.folderShortcut !== 'off' && !folderShortcuts.includes(prefs.folderShortcut)) {
      prefs.folderShortcut = defaults.folderShortcut
    }
  }

  function save() {
    try {
      fs.writeFileSync(file + '.tmp', JSON.stringify(data, null, 2))
      fs.renameSync(file + '.tmp', file)
      return true
    } catch (err) {
      log(err)
      showError('保存设置失败', err.message)
      return false
    }
  }

  // Failed edits must leave the previous array identity intact, including
  // for in-flight shelf drags which use that identity as their snapshot.
  function replace(key, next) {
    const previous = data[key]
    data[key] = next
    if (save()) return true
    data[key] = previous
    return false
  }

  // A bar layout change dismisses an open panel before applying preferences.
  // The caller owns effects such as device refresh, layout and login settings.
  function change(obj, onBarLayout) {
    if (!obj || typeof obj !== 'object') return
    if (Object.keys(obj).some(key => Object.hasOwn(barStyle, key) && !validStyle(key, obj[key]))) {
      return
    }
    if (Object.hasOwn(obj, 'folderShortcut') && obj.folderShortcut !== 'off' && !folderShortcuts.includes(obj.folderShortcut)) return
    if (Object.hasOwn(obj, 'barLayout')) {
      if (!validBar(obj.barLayout)) return
      onBarLayout()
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

    const { prefs } = data
    for (const [k, v] of Object.entries(obj)) {
      if (Object.hasOwn(defaults, k) && typeof v === typeof defaults[k]) {
        prefs[k] = v
      }
    }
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
    return { light: Object.keys(obj).every(lightKeys) }
  }

  return {
    load, save, change, normalizeShortcut,
    get prefs() { return data.prefs },
    get pins() { return data.pins },
    get folderPaths() { return data.folderPaths },
    get shelfPaths() { return data.shelfPaths },
    replacePins: next => replace('pins', next),
    replaceFolders: next => replace('folderPaths', next),
    replaceShelf: next => replace('shelfPaths', next),
  }
}

module.exports = { create }
