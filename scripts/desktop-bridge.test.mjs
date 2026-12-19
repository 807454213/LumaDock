import { test } from 'node:test'
import assert from 'node:assert/strict'
import path from 'node:path'
import { connectDesktop } from '../src/desktop-bridge.mjs'
import { mergeState } from '../src/state.mjs'
import { calendarStamp, afterCalendarPaint } from '../src/calendar-preview.mjs'
import { createRequire } from 'node:module'
const require = createRequire(import.meta.url)

function webview(role = 'dock') {
  const handlers = {}, events = {}, messages = [], timers = new Map(), windows = []
  let id = 0
  const channel = {
    addEventListener: (event, cb) => { handlers[event] = cb },
    postMessage: data => messages.push(JSON.parse(data)),
    postMessageWithAdditionalObjects: (data, files) => messages.push({ ...JSON.parse(data), files }),
  }
  const page = {
    chrome: { webview: channel }, opener: {},
    location: new URL('https://lumadock.example/index.html?view=1#' + role),
    open: (...args) => windows.push(args),
    setTimeout: f => { timers.set(++id, f); return id },
    clearTimeout: i => timers.delete(i),
    addEventListener: (event, cb) => { events[event] = cb },
  }
  const api = connectDesktop(page)
  const send = data => handlers.message({ data })
  const state = (data, icons = {}, unset = []) => send({ type: 'state', data, icons, unset })
  let snapshot
  api.listen(patch => { snapshot = mergeState(snapshot, patch, role) })
  return { api, page, send, messages, timers, events, windows, state, get: () => snapshot }
}

test('native icon deltas rebase on the latest order and release unpinned art', () => {
  const { state, get } = webview()
  const a = { path: 'a' }, b = { path: 'b' }
  state({ items: [a, b], hidden: false }, { a: 'png:a' })
  state({ hidden: true })
  state({ items: [{ path: 'group', members: [b, a] }] })
  state({}, { b: 'png:b' })
  assert.deepEqual(get().items[0].members.map(m => m.icon), ['png:b', 'png:a'])
  state({ items: [b] })
  state({ items: [a, b] })
  assert.equal(get().items[0].icon, undefined)
  assert.equal(get().items[1].icon, 'png:b')
})

test('a closed quick panel forgets group data and sends the current frame with each request', async () => {
  const { api, state, send, get, messages, timers } = webview('quick')
  state({ quickOpen: true, quickFrame: 30, group: { members: [{ path: 'x' }] } }, { x: 'png' })
  assert.equal(get().group.members[0].icon, 'png')
  const first = api.call('open', 'x')
  state({ quickOpen: false })
  assert.deepEqual(get(), { quickOpen: false })
  state({ quickOpen: true, quickFrame: 31, quickMode: 'controls' })
  const next = api.call('center-page', 'volume')
  assert.deepEqual(messages.map(m => m.frame), [30, 31])
  send({ type: 'reply', seq: messages[1].seq, data: 'ok' })
  send({ type: 'reply', seq: messages[0].seq, data: false })
  assert.deepEqual(await Promise.all([first, next]), [false, 'ok'])
  assert.equal(timers.size, 0)
  state({}, {}, ['quickMode'])
  assert.equal(get().quickMode, undefined)
})

test('native drops marshal File objects separately, empty drops never reach the filesystem', async () => {
  const { api, send, messages } = webview('finder')
  const file = { name: 'note', path: 'not-a-trusted-path' }
  assert.equal(await api.storeFiles([]), '')
  assert.equal(messages.length, 0)
  const adding = api.storeFolders([file])
  assert.equal(messages[0].cmd, 'folders-drop')
  assert.equal(messages[0].arg, null)
  assert.equal(messages[0].files[0], file)
  send({ type: 'reply', seq: messages[0].seq, data: { added: 1 } })
  assert.deepEqual(await adding, { added: 1 })
})

test('compose only opens same-app auxiliary views, never settings or remote URLs', () => {
  for (const kind of ['dock', 'finder', 'quick', 'settings']) {
    const { page, windows, send } = webview(kind)
    assert.equal(page.opener, null)
    for (const name of ['?view=2#finder', '?view=3#quick', '#settings', '/another.html#quick', 'https://other.example/index.html#quick']) {
      send({ type: 'compose', url: new URL(name, page.location).href })
    }
    assert.equal(windows.length, kind === 'dock' ? 2 : 0)
  }
})

test('meter callbacks are scoped to a device and expire on unmount', () => {
  const { api, send } = webview('quick')
  const levels = []
  const release = api.onInputLevel('mic1', v => levels.push(v))
  function input(id, level) { send({ type: 'meter', data: { id, level } }) }
  input('mic2', 90)
  input('mic1', 30)
  release()
  input('mic1', 80)
  assert.deepEqual(levels, [30])
})

test('the native package retains every v0.17.5 helper and includes no separate BarSpace process', () => {
  const { helpers } = require('./pack-desktop.cjs')
  const legacy = require('./pack.cjs').files.filter(name => name.endsWith('.exe'))
  assert.deepEqual(helpers.map(n => 'native/' + n + '.exe').sort(), legacy.sort())
  assert.ok(!helpers.includes('BarSpace'))
})

test('release builds strip local workspace and Cargo paths without splitting compiler arguments', () => {
  const { releaseEnvironment, checkBuildPaths } = require('./pack-desktop.cjs')
  const registry = path.resolve('example user', 'registry', 'index')
  const metadata = { packages: ['dep-a', 'dep-b'].map(dir =>
    ({ source: 'registry+test', manifest_path: path.join(registry, dir, 'Cargo.toml') })) }
  const base = { RUSTFLAGS: '-C debuginfo=0' }
  const flags = releaseEnvironment(metadata, base).CARGO_ENCODED_RUSTFLAGS.split('\x1f')
  assert.deepEqual(flags.slice(0, 2), ['-C', 'debuginfo=0'])
  assert.deepEqual(flags.slice(3), [`--remap-path-prefix=${registry}=third-party`])
  const encoded = { CARGO_ENCODED_RUSTFLAGS: '-C\x1flink-arg=option with spaces' }
  assert.ok(releaseEnvironment(metadata, encoded).CARGO_ENCODED_RUSTFLAGS.startsWith(encoded.CARGO_ENCODED_RUSTFLAGS + '\x1f'))
  assert.equal(base.CARGO_ENCODED_RUSTFLAGS, undefined)
  for (const encoding of ['utf8', 'utf16le']) {
    assert.throws(() => checkBuildPaths(Buffer.from(registry, encoding), metadata), /编译目录/)
  }
  checkBuildPaths(Buffer.from('third-party/dep-a/src/lib.rs'), metadata)
})

function lazyView() {
  const frames = []
  const page = { innerWidth: 1, innerHeight: 1, devicePixelRatio: 1,
    requestAnimationFrame: fn => frames.push(fn) }
  return { page, frames, tick: () => frames.shift()() }
}

test('a calendar parked at 1×1 waits for the resized grid, city and DPI before fast activation', () => {
  const { page, frames, tick } = lazyView()
  const ready = []
  afterCalendarPaint(page, '杭州', () => true, stamp => ready.push(stamp))
  tick()
  page.innerWidth = 372
  page.innerHeight = 484
  tick()
  assert.deepEqual(ready, [])
  tick()
  assert.deepEqual(ready, [calendarStamp(page, '杭州')])
  assert.notEqual(ready[0], calendarStamp(page, '上海'))
  assert.notEqual(ready[0], calendarStamp(page, '杭州', 'yesterday'))
  page.devicePixelRatio = 1.5
  assert.notEqual(ready[0], calendarStamp(page, '杭州'))
  assert.equal(frames.length, 0)
})

test('canceled and permanently hidden previews never signal a paint or keep an animation loop', () => {
  for (const current of [true, false]) {
    const { page, frames, tick } = lazyView()
    afterCalendarPaint(page, null, () => current, () => assert.fail('invalid preview'))
    for (let i = 0; frames.length && i < 6; ++i) tick()
    assert.equal(frames.length, 0)
  }
})
