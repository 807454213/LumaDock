const { test } = require('node:test')
const assert = require('node:assert/strict')
const path = require('node:path')
const { channel, controller } = require('../devices.cjs')

const wait = ms => new Promise(resolve => setTimeout(resolve, ms))

test('windowless helpers flush UTF-8 pipe responses before stdin closes', { skip: process.platform !== 'win32' }, async t => {
  const helper = channel(path.resolve(__dirname, '../native/Controls.exe'))
  t.after(helper.stop)
  const [invalid, audio] = await Promise.all([helper.ask('无效命令'), helper.ask('get')])
  assert.match(invalid.error, /命令或数值无效/)
  assert.ok('volume' in audio && 'muted' in audio)
})

test('volume feedback follows only successful, audible volume changes', async () => {
  const heard = []
  let audio = { volume: 20, muted: false }
  const factory = () => ({
    ask: cmd => cmd === 'radios' ? {} : audio,
    stop() {},
  })
  const api = controller({ factory, notify() {}, onVolumeChange: volume => heard.push(volume) })
  async function set(value, result, key = 'volume') {
    audio = result
    assert.equal(api.set({ key, value }), true)
    await wait(0)
  }
  try {
    api.read()
    await wait(0)
    await set(42, { volume: 42, muted: false })
    assert.deepEqual(heard, [42])
    await set(42, { volume: 42, muted: false })
    await set(true, { volume: 42, muted: true }, 'muted')
    await set(36, { volume: 36, muted: true })
    await set(false, { volume: 36, muted: false }, 'muted')
    await set(0, { volume: 0, muted: false })
    await set(60, { volume: 25, muted: false })
    await set(59, { volume: 59, muted: false, error: 'write failed' })
    audio = { volume: 80, muted: false }
    api.read()
    await wait(0)
    assert.deepEqual(heard, [42])
    await set(35, { volume: 35, muted: false })
    assert.deepEqual(heard, [42, 35])
  } finally {
    api.stop()
  }
})

test('volume feedback stays silent in read-only mode and after shutdown', async () => {
  for (const readonly of [true, false]) {
    const heard = []
    let finish
    const factory = () => ({
      ask(cmd) {
        if (cmd === 'radios') return {}
        if (cmd === 'get') return { volume: 30, muted: false }
        return new Promise(resolve => { finish = resolve })
      },
      stop() {},
    })
    const api = controller({ readonly, factory, notify() {}, onVolumeChange: v => heard.push(v) })
    api.read()
    await wait(0)
    assert.equal(api.set({ key: 'volume', value: 65 }), !readonly)
    assert.equal(!!finish, !readonly)
    assert.deepEqual(heard, [])
    api.stop()
    finish?.({ volume: 65, muted: false })
    await wait(0)
    assert.deepEqual(heard, [])
  }
})

test('a blocked radio operation does not delay or reset audio', async () => {
  const workers = []
  let finishRadio
  const factory = () => {
    const worker = {
      stopped: false,
      requests: [],
      ask(cmd, timeout) {
        this.requests.push({ cmd, timeout })
        if (cmd === 'radios') return { wifi: true, bluetooth: true }
        if (cmd === 'wifi 0') return new Promise(resolve => { finishRadio = resolve })
        if (cmd === 'get') return { volume: 10, muted: false }
        if (cmd === 'volume 42') return { volume: 42, muted: false }
        assert.fail('Unexpected device command: ' + cmd)
      },
      stop() { this.stopped = true },
    }
    workers.push(worker)
    return worker
  }
  const api = controller({ notify() {}, factory })
  try {
    api.read()
    await wait(0)
    assert.equal(api.set({ key: 'wifi', value: false }), true)
    assert.equal(api.set({ key: 'volume', value: 42 }), true)
    await wait(0)
    assert.equal(api.state.volume, 42)
    assert.equal(api.state.wifi, true)
    const audio = workers.find(w => w.requests.some(r => r.cmd === 'get'))
    const radio = workers.find(w => w.requests.some(r => r.cmd === 'radios'))
    assert.notEqual(audio, radio)
    assert.deepEqual(audio.requests.map(r => r.cmd), ['get', 'volume 42'])
    assert.ok(radio.requests[0].timeout > 8000)
    assert.ok(radio.requests[1].timeout > 38000)
    finishRadio(null)
    await wait(0)
    assert.equal(api.state.wifi, null)
    assert.equal(api.state.volume, 42)
  } finally {
    api.stop()
  }
  assert.ok(workers.every(w => w.stopped))
})

test('channel retires idle helpers and restarts immediately on next request', async () => {
  const script = `
    const rl = require('node:readline').createInterface({ input: process.stdin });
    rl.on('line', line => console.log(JSON.stringify({ pid: process.pid, echo: line })));
  `
  const helper = channel(process.execPath, ['-e', script], { idleMs: 120 })
  try {
    const first = await helper.ask('ping-1')
    assert.equal(first.echo, 'ping-1')
    const second = await helper.ask('ping-2')
    assert.equal(second.pid, first.pid)

    await wait(240)
    const third = await helper.ask('ping-3')
    assert.equal(third.echo, 'ping-3')
    assert.notEqual(third.pid, first.pid)
  } finally {
    helper.stop()
  }
})

test('native Controls.exe reads audio and WinRT radio states without PowerShell', { skip: process.platform !== 'win32' }, async () => {
  const exe = path.resolve(__dirname, '../native/Controls.exe')
  const helper = channel(exe, [], { idleMs: 150 })
  try {
    const audio = await helper.ask('get')
    assert.equal(typeof audio, 'object')
    assert.ok('volume' in audio && 'muted' in audio)

    const radios = await helper.ask('radios')
    assert.equal(typeof radios, 'object')
    assert.ok('wifi' in radios && 'bluetooth' in radios)
    assert.equal(radios.error, null)

    const bad = await helper.ask('wifi 9')
    assert.equal(bad.error, 'invalid-command')
  } finally {
    helper.stop()
  }
})

test('one tagged pipe keeps serving audio after radio timeout and ignores a late response', async t => {
  const script = `
    const rl = require('node:readline').createInterface({ input: process.stdin })
    rl.on('line', line => {
      const [id, lane, cmd] = line.split(' ')
      const reply = () => console.log(JSON.stringify({ id: Number(id), result: { cmd, pid: process.pid } }))
      if (lane === 'radio') setTimeout(reply, 180)
      else if (cmd === 'last') setTimeout(reply, 240)
      else reply()
    })
  `
  const pipe = channel(process.execPath, ['-e', script], { tagged: true })
  t.after(pipe.stop)
  const first = await pipe.ask('av first')
  const blocked = pipe.ask('radio slow', 50)
  const concurrent = await pipe.ask('av second')
  assert.deepEqual(concurrent, { cmd: 'second', pid: first.pid })
  assert.equal(await blocked, null)
  assert.deepEqual(await pipe.ask('av last'), { cmd: 'last', pid: first.pid })
})

test('only consecutive AV timeouts restart a tagged helper and settle its pending work', async t => {
  const script = `
    const rl = require('node:readline').createInterface({ input: process.stdin })
    rl.on('line', line => {
      const [id, lane, cmd] = line.split(' ')
      if (cmd !== 'hang') console.log(JSON.stringify({ id: Number(id), result: process.pid }))
    })
  `
  const pipe = channel(process.execPath, ['-e', script], { tagged: true })
  t.after(pipe.stop)
  const pid = await pipe.ask('av get')
  assert.ok(pid)
  for (const lane of ['radio', 'radio', 'av']) assert.equal(await pipe.ask(lane + ' hang', 35), null)
  assert.equal(await pipe.ask('av get'), pid)
  assert.equal(await pipe.ask('av hang', 35), null)
  assert.equal(await pipe.ask('radio radios'), pid)
  const pending = pipe.ask('radio hang', 5000)
  assert.equal(await pipe.ask('av hang', 35), null)
  const next = await pipe.ask('av get')
  assert.ok(next && next !== pid)
  assert.equal(await pending, null)
  assert.equal(await pipe.ask('radio radios'), next)
  assert.equal(await pipe.ask('av hang', 35), null)
  assert.equal(await pipe.ask('av get'), next)
})

test('one native Controls pipe serves both lanes concurrently', { skip: process.platform !== 'win32' }, async t => {
  const pipe = channel(path.resolve(__dirname, '../native/Controls.exe'), ['--dual'], { tagged: true, onEvent() {} })
  t.after(pipe.stop)
  const [radio, audio] = await Promise.all([pipe.ask('radio radios'), pipe.ask('av get')])
  assert.ok('wifi' in radio && 'bluetooth' in radio)
  assert.ok('volume' in audio && 'muted' in audio)
})

test('idle radio reconciliation slows down, active panels and wake refresh immediately', async t => {
  t.mock.timers.enable({ apis: ['setInterval'] })
  const calls = []
  const api = controller({ notify() {}, factory: lane => ({
    ask: () => { calls.push(lane); return {} }, stop() {},
  }) })
  t.after(api.stop)
  api.start()
  await wait(0)
  for (let i = 0; i < 5; i++) { t.mock.timers.tick(5000); await wait(0) }
  assert.equal(calls.filter(x => x === 'radio').length, 1)
  assert.equal(calls.filter(x => x === 'av').length, 6)
  t.mock.timers.tick(5000)
  await wait(0)
  assert.equal(calls.filter(x => x === 'radio').length, 2)
  for (const mode of ['controls', 'wifi', 'bluetooth']) {
    calls.length = 0
    api.open(mode)
    await wait(0)
    t.mock.timers.tick(5000)
    await wait(0)
    api.open(null)
    api.read()
    await wait(0)
    assert.deepEqual(calls, ['av', 'radio', 'av', 'radio', 'av', 'radio'])
  }
})
