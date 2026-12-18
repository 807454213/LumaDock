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
