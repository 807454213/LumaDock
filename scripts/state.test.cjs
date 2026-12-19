const { test } = require('node:test')
const assert = require('node:assert/strict')
const { createSender } = require('../state.cjs')

async function fixture() {
  const { mergeState } = await import('../src/state.mjs')
  const send = createSender()
  const state = {
    items: [{ path: 'A', icon: 'data:image/png;base64,example', wins: [] }],
    hidden: false, geo: { w: 2 }, prefs: { top: true }, devices: { volume: 20 },
    active: '桌面', media: {}, shelfPaths: [], displays: () => [{ id: '1' }],
    updateInfo: { current: '1' }, quickOpen: false, quickMode: 'controls',
    hardware: { brightness: { items: [] }, volume: { items: [] } }, hotspot: { enabled: false },
  }
  const targets = {}
  const out = []
  for (const kind of ['dock', 'finder', 'quick', 'settings']) {
    const target = targets[kind] = { send(channel, patch) {
      assert.equal(channel, 'state')
      out.push({ kind, patch })
      target.data = mergeState(target.data, structuredClone(patch), kind)
    } }
    send(target, kind, state)
    assert.equal(out.length, 0)
    send(target, kind, state, true)
    out.length = 0
  }
  function publish(change, reload) {
    Object.assign(state, change)
    for (const [kind, target] of Object.entries(targets)) send(target, kind, state, reload === kind)
    return out.splice(0)
  }
  return { state, targets, publish }
}

test('active, media, shelf, device and layout updates reach only subscribed windows', async () => {
  const { state, targets, publish } = await fixture()
  assert.deepEqual(publish({}), [])
  const media = { title: 'test' }
  assert.deepEqual(publish({ active: 'app', media, shelfPaths: ['one'] }), [
    { kind: 'finder', patch: { active: 'app', media, shelfCount: 1 } },
  ])
  state.devices.volume = 51
  assert.deepEqual(publish({}).map(x => x.kind), ['finder', 'settings'])
  assert.deepEqual(publish({ hidden: true }), [{ kind: 'dock', patch: { hidden: true } }])
  assert.deepEqual(publish({ geo: { w: 4 } }), [{ kind: 'dock', patch: { geo: { w: 4 } } }])
  assert.deepEqual(publish({ items: structuredClone(state.items) }), [])
  state.prefs.top = false
  const patches = publish({})
  assert.equal(patches.length, 3)
  for (const { patch } of patches) assert.deepEqual(patch, { prefs: { top: false } })
  assert.deepEqual(targets.quick.data, { quickOpen: false })
  assert.deepEqual(Object.keys(targets.dock.data).sort(), ['geo', 'hidden', 'items', 'prefs'])
  assert.equal(publish({}, 'dock')[0].patch.items[0].icon, state.items[0].icon)
})

test('island themes change only preferences and preserve open music and the idle panel', async () => {
  const { targets, publish } = await fixture()
  const styles = require('../bar-style.json')
  const themes = require('../island-themes.json')
  assert.equal(styles.islandTheme, 'obsidian')
  assert.ok(themes.glass)
  const media = { title: '测试曲目', playing: true }
  publish({ media })
  for (const islandTheme of Object.keys(themes)) {
    const prefs = { top: true, ...styles, islandMusic: true, islandTheme }
    const changes = publish({ prefs })
    assert.deepEqual(changes.map(c => c.kind), ['dock', 'finder', 'settings'])
    for (const { patch } of changes) assert.deepEqual(patch, { prefs })
    assert.equal(targets.finder.data.prefs.islandTheme, islandTheme)
    assert.deepEqual(targets.finder.data.media, media)
    assert.deepEqual(publish({ prefs: { ...prefs } }), [])
  }
})

test('icon patches survive title changes, regrouping, new icons, empty icons and removal', async () => {
  const { targets, publish, state } = await fixture()
  const first = { ...state.items[0], wins: [{ hwnd: '1', title: '窗口' }] }
  const second = { path: 'B', icon: 'new' }
  const group = { path: 'group', members: [first, second] }
  for (const items of [[first], [group], [second, first]]) {
    const changes = publish({ items })
    assert.deepEqual(changes.map(x => x.kind), ['dock'])
    assert.ok(!JSON.stringify(changes).includes('base64'))
    assert.deepEqual(targets.dock.data.items, items)
  }
  for (const items of [[{ ...first, icon: 'updated' }], [{ ...first, icon: '' }], [], [first]]) {
    publish({ items })
    assert.deepEqual(targets.dock.data.items, items)
  }
})

test('quick keeps only the visible page and drops its data while hidden', async () => {
  const { targets, publish, state } = await fixture()
  const quick = targets.quick
  assert.deepEqual(publish({ quickOpen: true }).map(x => x.kind), ['finder', 'quick'])
  assert.equal(quick.data.hardware, undefined)
  state.hotspot.enabled = true
  assert.deepEqual(publish({}), [{ kind: 'quick', patch: { hotspot: { enabled: true } } }])
  publish({ quickMode: 'volume', soundPage: 'input' })
  assert.deepEqual(Object.keys(quick.data.hardware), ['volume'])
  assert.equal(quick.data.hotspot, undefined)
  state.hardware.brightness.items.push('unused')
  assert.deepEqual(publish({}), [])
  publish({ quickMode: 'shelf', shelfPaths: ['file'] })
  assert.equal(quick.data.hardware, undefined)
  assert.deepEqual(quick.data.shelfPaths, ['file'])
  publish({ quickOpen: false })
  assert.deepEqual(quick.data, { quickOpen: false })
  assert.equal(targets.finder.data.active, '桌面')
  assert.deepEqual(publish({ shelfPaths: ['second'] }), [])
  publish({ quickOpen: true })
  assert.deepEqual(quick.data.shelfPaths, ['second'])
})

test('a new presentation of the same panel sends its frame only to the quick window', async () => {
  const { targets, publish } = await fixture()
  publish({ quickOpen: true, quickFrame: 1 })
  assert.equal(targets.quick.data.quickFrame, 1)
  assert.deepEqual(publish({ quickFrame: 2 }), [{ kind: 'quick', patch: { quickFrame: 2 } }])
  assert.deepEqual(publish({}), [])
  publish({ quickOpen: false })
  assert.deepEqual(targets.quick.data, { quickOpen: false })
  assert.deepEqual(publish({ quickFrame: 3 }), [])
})

test('folder drag previews keep a mounted shelf only until the drag leaves', async () => {
  const { targets: { quick, finder }, publish } = await fixture()
  const folderPaths = ['D:/projects', 'E:/projects']
  publish({ quickOpen: true, quickMode: 'shelf', shelfPaths: ['file'], folderPaths })
  assert.equal(quick.data.folderPaths, undefined)
  publish({ quickMode: 'folders', folderPreview: { shelfX: 0, icon: true } })
  assert.equal(quick.data.folderPreview, true)
  assert.deepEqual(quick.data.folderPaths, folderPaths)
  assert.deepEqual(quick.data.shelfPaths, ['file'])
  assert.equal(finder.data.folderPaths, undefined)
  assert.equal(finder.data.shelfPaths, undefined)
  assert.deepEqual(publish({ folderPreview: { shelfX: 0, panel: true } }), [])
  publish({ quickMode: 'shelf', folderPreview: null })
  assert.equal(quick.data.folderPreview, undefined)
  assert.equal(quick.data.folderPaths, undefined)
  publish({ quickMode: 'folders', folderPreview: { shelfX: null } })
  assert.equal(quick.data.shelfPaths, undefined)
  publish({ quickOpen: false })
  assert.deepEqual(quick.data, { quickOpen: false })
})

test('finder receives a deadline and transfer-only progress, without stats or idle downloads', async () => {
  const { state, publish, targets } = await fixture()
  assert.equal(targets.finder.data.deadline, 0)
  assert.ok(!('updateProgress' in targets.finder.data))
  const changed = change => publish(change).filter(msg => msg.kind !== 'settings')
  const deadline = Date.now() + 60000
  assert.deepEqual(changed({ deadline }), [{ kind: 'finder', patch: { deadline } }])
  state.updateInfo.available = { savedBytes: 5, size: 150, page: 'private' }
  state.updateInfo.progress = { label: '正在连接 GitHub', percent: 3, resumable: true }
  assert.deepEqual(changed({}), [])
  const progress = { label: '正在续传', percent: 35 }
  state.updateInfo.progress = { ...progress, stats: { receivedBytes: 35, bytesPerSecond: 240 } }
  assert.deepEqual(changed({}), [{ kind: 'finder', patch: { updateProgress: progress } }])
  state.updateInfo.progress = { ...progress, stats: { receivedBytes: 35, bytesPerSecond: 150 } }
  assert.deepEqual(changed({}), [])
  state.updateInfo.progress = { label: '正在解压', percent: 100 }
  assert.deepEqual(changed({ deadline: 0 }), [{ kind: 'finder', patch: { updateProgress: undefined, deadline: 0 } }])
  state.updateInfo.progress = null
  assert.deepEqual(changed({}), [])
})

// Inspect the production list without executing Electron, the packager, or any
// optional personal config. Include lazy requires inside handlers and smoke hooks.
test('runtime manifest includes the complete local dependency graph without cycles', async () => {
  const fs = require('node:fs')
  const path = require('node:path')
  const { createRequire } = require('node:module')
  const { parseAst } = await import('vite')
  const { files } = require('./pack.cjs')
  const manifest = new Set(files)
  assert.equal(manifest.size, files.length)
  assert.ok(!manifest.has('personal.json') && !manifest.has('personal-icons'))
  const root = path.resolve(__dirname, '..')
  const visiting = new Set()
  const visited = new Set()

  function check(file) {
    const route = [...visiting, file].join(' -> ')
    assert.ok(manifest.has(file), 'Missing from scripts/pack.cjs: ' + route)
    assert.ok(!visiting.has(file), 'Circular dependency: ' + route)
    if (visited.has(file) || file.endsWith('.json')) return
    visiting.add(file)
    const source = path.join(root, file)
    const local = createRequire(source)
    function walk(node) {
      if (!node || typeof node !== 'object') return
      if (node.type === 'CallExpression' && node.callee.type === 'Identifier' && node.callee.name === 'require') {
        const specifier = node.arguments[0]?.value
        assert.equal(typeof specifier, 'string', 'Uncheckable require in ' + file)
        if (!specifier.startsWith('.')) return
        // Only the private build can supply this optional, existence-guarded file.
        if (file === 'default-pins.cjs' && specifier === './personal.json') return
        const relative = path.relative(root, local.resolve(specifier))
        check(relative.split(path.sep).join('/'))
      }
      for (const child of Object.values(node)) walk(child)
    }
    walk(parseAst(fs.readFileSync(source, 'utf8')))
    visiting.delete(file)
    visited.add(file)
  }

  check(require('../package.json').main)
  check('preload.cjs')
  assert.ok(visited.has('smoke.cjs'))
})

function profileFixture(t) {
  const fs = require('node:fs')
  const path = require('node:path')
  const dir = fs.mkdtempSync(path.join(__dirname, 'profile-test-'))
  const file = path.join(dir, 'dock.json')
  t.after(() => fs.rmSync(dir, { recursive: true, force: true }))
  const errors = []
  const store = require('../prefs-store.cjs').create({
    file, initialPins: [], log: err => errors.push(err), showError: title => errors.push(title),
  })
  return { file, store, errors }
}

test('profile migration preserves user launchers and validates layout and style before saving', t => {
  const fs = require('node:fs')
  const { file, store, errors } = profileFixture(t)
  const layout = require('../bar-layout.json')
  const style = require('../bar-style.json')
  const pins = [{ path: 'C:\\bin\\test.lnk', target: 'C:\\bin\\test.exe', args: ['--example'], icon: 'custom.png' }]
  const prefs = {
    barLayout: { ...layout, left: [...layout.left.filter(key => key !== 'shelf'), 'media'], positions: { media: 0.4 } },
    centerClock: false, barIconSize: 99, islandTheme: 'invalid', folderShortcut: 'invalid',
    weatherCity: { name: '杭州' }, legacyFlag: 'retained',
  }
  fs.writeFileSync(file, JSON.stringify({
    prefs, pins, folderPaths: ['C:\\Work', 'c:/work', 'relative'],
    shelfPaths: Array.from({ length: 205 }, (_, i) => 'D:\\file' + i),
  }))
  store.load()
  store.normalizeShortcut()
  assert.deepEqual(store.prefs.barLayout, { ...layout, positions: {} })
  assert.equal(store.prefs.islandMusic, true)
  assert.equal(store.prefs.centerClock, false)
  assert.equal(store.prefs.barIconSize, style.barIconSize)
  assert.equal(store.prefs.islandTheme, style.islandTheme)
  assert.equal(store.prefs.folderShortcut, require('../folder-shortcuts.json')[0])
  assert.deepEqual(store.folderPaths, ['C:\\Work'])
  assert.equal(store.shelfPaths.length, 200)

  const before = structuredClone(store.prefs)
  for (const invalid of [{ barLayout: {} }, { barGap: 3 }, { devicePack: 'bad' }, { folderShortcut: 'bad' }]) {
    assert.equal(store.change({ ...invalid, centerClock: true }, assert.fail), undefined)
    assert.deepEqual(store.prefs, before)
  }
  let closed = false
  const change = store.change({ barLayout: layout, barGap: 12 }, () => {
    assert.deepEqual(store.prefs, before)
    closed = true
  })
  assert.ok(closed && change.light)
  assert.equal(store.change({ size: 64, unknown: true }).light, false)
  assert.equal(store.save(), true)
  assert.equal(fs.existsSync(file + '.tmp'), false)
  const saved = JSON.parse(fs.readFileSync(file, 'utf8'))
  assert.deepEqual(saved, {
    prefs: { ...before, barLayout: layout, barGap: 12, size: 64 },
    pins, folderPaths: store.folderPaths, shelfPaths: store.shelfPaths,
  })
  assert.deepEqual(errors, [])
})

test('profile save failure rolls back the original pins, folders and in-flight shelf snapshot', t => {
  const fs = require('node:fs')
  const { file, store, errors } = profileFixture(t)
  assert.ok(store.save())
  const previous = fs.readFileSync(file, 'utf8')
  fs.mkdirSync(file + '.tmp')
  for (const [key, replace] of [
    ['pins', store.replacePins], ['folderPaths', store.replaceFolders], ['shelfPaths', store.replaceShelf],
  ]) {
    const original = store[key]
    assert.equal(replace(key === 'pins' ? [{ path: 'C:\\test.exe' }] : ['C:\\Work']), false)
    assert.equal(store[key], original)
    assert.equal(fs.readFileSync(file, 'utf8'), previous)
    assert.ok(errors.shift() instanceof Error)
    assert.equal(errors.shift(), '保存设置失败')
  }
  fs.rmdirSync(file + '.tmp')
  assert.ok(store.replaceFolders(['C:\\Work']))
  assert.deepEqual(JSON.parse(fs.readFileSync(file, 'utf8')).folderPaths, ['C:\\Work'])
})
