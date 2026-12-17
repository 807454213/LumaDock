const { test } = require('node:test')
const assert = require('node:assert/strict')
const { setImmediate: flush } = require('node:timers/promises')
const { channel } = require('../devices.cjs')
const host = require('../host.cjs')
const media = require('../media.cjs')

test('unsolicited notifications do not consume queued replies, including null frames', async t => {
  const events = []
  const helper = channel(process.execPath, ['-e', `
    const rl = require('node:readline').createInterface({ input: process.stdin })
    rl.on('line', line => {
      console.log(JSON.stringify({ event: 'frame' }))
      console.log(line)
    })
  `], { onEvent: type => events.push(type) })
  t.after(helper.stop)
  const replies = await Promise.all(['null', 'false', '["ok"]'].map(s => helper.ask(s)))
  assert.deepEqual(replies, [null, false, ['ok']])
  assert.deepEqual(events, ['frame', 'frame', 'frame'])
})

test('windows use short polling until hooks work, recover on exit and stop cleanly', async t => {
  t.mock.timers.enable({ apis: ['setInterval'] })
  let hooks, frames = 0, lists = 0
  const manager = host.create((file, args, options) => { hooks = options; return {} })
  const watch = manager.watch({ readFrame: () => frames++, readList: () => lists++ })
  await flush()
  t.mock.timers.tick(160)
  await flush()
  assert.deepEqual([frames, lists], [2, 1])
  hooks.onEvent('watching')
  t.mock.timers.tick(14999)
  assert.deepEqual([frames, lists], [2, 1])
  t.mock.timers.tick(1)
  await flush()
  hooks.onEvent('frame')
  await flush()
  assert.deepEqual([frames, lists], [4, 2])
  hooks.onEvent('windows')
  await flush()
  assert.deepEqual([frames, lists], [5, 3])
  hooks.onClose()
  t.mock.timers.tick(160)
  await flush()
  assert.equal(frames, 6)
  t.mock.timers.tick(940)
  await flush()
  assert.equal(lists, 4)
  hooks.onEvent('watching')
  await flush()
  assert.equal(lists, 5)
  watch.stop()
  const counts = [frames, lists]
  hooks.onClose()
  hooks.onEvent('windows')
  t.mock.timers.tick(60000)
  await flush()
  assert.deepEqual([frames, lists], counts)
})

test('a slow window list retains one trailing change without blocking foreground checks', async () => {
  let hooks, frames = 0, lists = 0, finish
  const manager = host.create((file, args, options) => { hooks = options; return {} })
  const watch = manager.watch({
    readFrame: () => frames++,
    readList: () => ++lists === 1 ? new Promise(r => { finish = r }) : undefined,
  })
  try {
    hooks.onEvent('watching')
    await flush()
    for (let i = 0; i < 20; i++) hooks.onEvent('windows')
    await flush()
    assert.equal(lists, 1)
    assert.ok(frames >= 2)
    finish()
    await flush()
    assert.equal(lists, 2)
  } finally { watch.stop() }
})

function player(t, answer) {
  t.mock.timers.enable({ apis: ['setInterval'] })
  let hooks
  const calls = []
  const api = media.create({
    notify() {},
    factory(file, args, options) {
      hooks = options
      return {
        ask(line) {
          calls.push(line)
          return answer(line, calls.length)
        },
        stop() { options.onClose() },
      }
    },
  })
  api.enable(true)
  t.after(() => api.enable(false))
  return { api, calls, hooks }
}

test('media events, session fallback, idle reconciliation and disabled player', async t => {
  const { api, calls, hooks } = player(t, () => ({}))
  await flush()
  hooks.onEvent('watching')
  t.mock.timers.tick(29999)
  assert.deepEqual(calls, ['status'])
  t.mock.timers.tick(1)
  await flush()
  hooks.onEvent('media')
  await flush()
  assert.equal(calls.length, 3)
  hooks.onClose()
  t.mock.timers.tick(2000)
  await flush()
  assert.equal(calls.length, 4)
  api.enable(false)
  t.mock.timers.tick(60000)
  hooks.onEvent('media')
  await flush()
  assert.equal(calls.length, 4)
})

test('track changes during a read are coalesced', async t => {
  let finish
  const { api, calls, hooks } = player(t, (_, n) =>
    n === 1 ? new Promise(r => { finish = r }) : { title: 'track ' + n })
  hooks.onEvent('media')
  hooks.onEvent('media')
  hooks.onEvent('media')
  finish({ title: 'old' })
  await flush()
  assert.equal(calls.length, 2)
  assert.equal(api.state.title, 'track 2')
})

test('disabling and reopening before a slow media read ends discards its result', async t => {
  let finish
  const { api } = player(t, (_, n) =>
    n === 1 ? new Promise(r => { finish = r }) : { title: 'new' })
  api.enable(false)
  api.enable(true)
  finish({ title: 'old' })
  await flush()
  assert.equal(api.state.title, 'new')
})

test('a playback event during a pending write waits for command completion', async t => {
  let finish
  const { api, calls, hooks } = player(t, (line, n) => {
    if (line === 'status') return { source: 'fixture', playing: n === 1, pause: true }
    return new Promise(resolve => { finish = resolve })
  })
  await flush()
  hooks.onEvent('watching')
  const result = api.control('pause', 'fixture')
  hooks.onEvent('media')
  assert.equal(api.state.busy, true)
  assert.equal(calls.length, 2)
  finish({ ok: true })
  assert.equal(await result, true)
  assert.equal(api.state.playing, false)
  assert.equal(api.state.busy, false)
  assert.equal(calls.length, 3)
})

test('NetEase detail polling and seek survive event mode and reject stale tracks', async t => {
  const source = 'cloudmusic.exe'
  const track = { source, title: 'song', artist: 'artist', album: '', cloudProgress: true,
    percent: true, seek: true, seekMin: 0, seekMax: 100 }
  const { api, calls, hooks } = player(t, line => {
    if (line === 'status') return { source }
    if (line === 'details') return track
    return { ok: true }
  })
  await flush()
  hooks.onEvent('watching')
  api.showDetails(true)
  await flush()
  t.mock.timers.tick(2000)
  await flush()
  assert.deepEqual(calls, ['status', 'details', 'details'])
  assert.equal(await api.control('seek', source, { ...track, title: 'old', seconds: 30 }), false)
  assert.equal(await api.control('seek', source, { ...track, seconds: 30 }), true)
  assert.equal(JSON.parse(calls[3]).fraction, '0.3')
  assert.equal(calls[4], 'details')
  api.showDetails(false)
  await flush()
  t.mock.timers.tick(29999)
  assert.equal(calls.length, 6)
  assert.equal(calls[5], 'status')
  assert.equal(await api.control('seek', source, { ...track, seconds: 30 }), false)
})

test('unchanged device samples stay quiet without suppressing writes or disconnection', async t => {
  const updates = []
  let audio = { volume: 35, muted: false }
  const device = require('../devices.cjs').controller({
    notify: state => updates.push(state),
    factory: () => ({ ask: cmd => cmd === 'radios' ? { wifi: true, bluetooth: false } : audio, stop() {} }),
  })
  t.after(device.stop)
  device.read()
  await flush()
  device.read()
  await flush()
  assert.equal(updates.length, 2)
  device.set({ key: 'volume', value: 35 })
  await flush()
  assert.equal(updates.length, 3)
  audio = null
  device.read()
  await flush()
  assert.equal(updates.length, 4)
  assert.equal(updates.at(-1).volume, null)
})

test('unchanged detection results skip repaints, changes and explicit writes reach the panel', async t => {
  const actions = []
  let value = 35
  const display = require('../hardware.cjs').create({
    notify: (mode, action) => actions.push(action),
    factory: () => ({
      ask: () => ({ items: [{ id: 'screen', value, writable: true }] }),
      stop() {},
    }),
  })
  t.after(display.stop)
  for (value of [35, 35, 36]) {
    display.run({ mode: 'brightness' })
    await flush()
  }
  display.run({ mode: 'brightness', action: 'set', id: 'screen', value })
  await flush()
  assert.deepEqual(actions, ['list', 'list', 'set'])
})
