const path = require('node:path').win32
const NAME = 'LumaDock.Desktop'
const LEGACY = 'electron.app.Electron'

// An existing, enabled per-user Run entry is the only authority to migrate.
// A preference saved before the user disabled startup in Task Manager is not.
function create(app, exe) {
  const same = (a, b) => path.normalize(a).toLowerCase() === path.normalize(b).toLowerCase()
  function item(name, file) {
    if (!file || path.basename(file).toLowerCase() !== 'lumadock.exe') return
    const { launchItems } = app.getLoginItemSettings({ path: file })
    return launchItems.find(entry => entry.scope === 'user' && entry.name === name &&
      same(entry.path, file) && entry.args.length === 0)
  }
  function enabled() {
    return !!item(NAME, exe)?.enabled
  }
  function set(on) {
    app.setLoginItemSettings({ name: NAME, path: exe, openAtLogin: on, enabled: on })
    if (enabled() !== on) throw Error('Windows did not apply the Luma Dock startup setting')
  }
  function migrate(paths) {
    const current = item(NAME, paths[NAME])
    const legacy = item(LEGACY, paths[LEGACY])
    if (current ? !current.enabled : !legacy?.enabled) return
    if (!current || !same(current.path, exe)) set(true)
    // Never delete another Electron program's generic startup entry.
    if (legacy?.enabled && item(LEGACY, legacy.path)?.enabled && enabled()) {
      app.setLoginItemSettings({ name: LEGACY, path: legacy.path, openAtLogin: false })
    }
  }
  return { enabled, set, migrate }
}

module.exports = { create }
