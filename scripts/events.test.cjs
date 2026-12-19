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
  let hooks, frames = 0, lists = 0, wakes = 0
  const manager = host.create((file, args, options) => { hooks = options; return {} })
  const watch = manager.watch({ readFrame: () => frames++, readList: () => lists++, wake: () => wakes++ })
  hooks.onEvent('screen-on')
  assert.equal(wakes, 1)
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
  hooks.onEvent('screen-on')
  assert.equal(wakes, 1)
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

test('AppBar uses the existing host, scales physical bounds, discards stale monitors and restores after exit', async t => {
  t.mock.timers.enable({ apis: ['setTimeout'] })
  const requests = [], updates = []
  let hooks, started = 0
  const worker = host.create((file, args, options) => {
    started++
    assert.match(file, /WindowHost\.exe$/)
    hooks = options
    return { async ask(cmd) { requests.push(cmd); return true }, finish() {} }
  })
  const screen = {
    dipToScreenPoint: ({ x, y }) => ({ x: x * 2, y: y * 2 }),
    screenToDipRect: (_, r) => ({ x: r.x / 2, y: r.y / 2, width: r.width / 2, height: r.height / 2 }),
    getDisplayMatching: rect => ({ id: rect.x < 0 ? 2 : 1 }),
  }
  const display = { id: 1, scaleFactor: 2, bounds: { x: 0, y: 0, width: 800, height: 600 } }
  const second = { ...display, id: 2, bounds: { ...display.bounds, x: -800 } }
  const service = require('../workspace.cjs')(screen, r => updates.push(r), assert.fail, worker)
  const reply = (token, x, y = 0) => hooks.onEvent('bar', { token, x, y, width: 1600, height: 78 })
  service.sync(display)
  service.sync(display)
  reply(1, 0)
  assert.deepEqual(updates.at(-1), { x: 0, y: 0, width: 800, height: 39 })
  service.sync(second)
  reply(2, -1600)
  reply(1, 0)
  assert.deepEqual(updates.at(-1), { x: -800, y: 0, width: 800, height: 39 })
  reply(2, -1600, 32)
  assert.equal(updates.at(-1).y, 16)
  hooks.onClose()
  assert.equal(updates.at(-1), null)
  t.mock.timers.tick(2500)
  reply(3, -1600)
  service.sync(null)
  reply(3, -1600)
  assert.equal(updates.at(-1), null)
  service.sync(display)
  service.stop()
  hooks.onClose()
  t.mock.timers.tick(5000)
  assert.equal(started, 1)
  assert.deepEqual(requests, ['bar 1 800 600 78', 'bar 2 -800 600 78', 'bar 3 -800 600 78',
    'bar off', 'bar 5 800 600 78', 'bar off'])
})

test('artwork is shared in flight and old track or disconnected replies are discarded', async t => {
  let finish, song = {source:'player',title:'One',artist:'Host',album:'Test'}
  const { api, calls } = player(t, line => line === 'status' ? song : new Promise(resolve => { finish = resolve }))
  await flush()
  assert.equal(await api.cover({...song,album:'Different'}),null)
  const first = api.cover(song), second = api.cover({...song,position:2})
  assert.equal(calls.length,2)
  assert.equal(JSON.parse(calls[1]).action,'cover')
  finish({cover:'one'})
  assert.deepEqual(await Promise.all([first,second]),['one','one'])
  const old = api.cover(song)
  song = {...song,title:'Two'}
  await api.refresh()
  finish({cover:'one'})
  assert.equal(await old,null)
  const stopped = api.cover(song)
  api.enable(false)
  finish({cover:'two'})
  assert.equal(await stopped,null)
})

test('thumbnail tint reads BGRA, skips borders, and falls back for monochrome and missing art', () => {
  const { albumTint, thumbnail } = require('../island-art.cjs')
  assert.equal(albumTint(Buffer.from([25,25,230,255,255,255,255,255])), '#ff8383')
  assert.equal(albumTint(Buffer.from([110,55,55,255,10,240,90,0])), '#8383ff')
  assert.equal(albumTint(Buffer.from([35,35,35,255,248,248,248,255])),null)
  assert.equal(thumbnail({},null),null)
  assert.equal(thumbnail({},'https://example.com/album.png'),null)
  assert.equal(thumbnail({createFromDataURL:()=>({isEmpty:()=>true})},'data:image/png;base64,AAAA'),null)
})
