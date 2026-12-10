const { test } = require('node:test')
const assert = require('node:assert/strict')
const { spawnSync } = require('node:child_process')
const path = require('node:path')
const { create } = require('../hotspot.cjs')

const flush = () => new Promise(resolve => setImmediate(resolve))
const off = { enabled: false, available: true, busy: false, clients: 0, error: null }
const on = { ...off, enabled: true, clients: 2 }

function mock(answer, readonly = false) {
  const commands = []
  const api = create({
    readonly, notify() {},
    factory(exe, args, options) {
      assert.ok(exe.endsWith('Hotspot.exe'))
      assert.ok(options.idleMs > 5000)
      return {
        ask(cmd) { commands.push(cmd); return answer(cmd) },
        stop() { commands.push('stop') },
      }
    },
  })
  return { api, commands }
}

test('hotspot opens on demand, refuses duplicate writes and reports client counts', async () => {
  const { api, commands } = mock(cmd => cmd === 'on' ? on : off)
  assert.equal(await api.set(true), false)
  assert.deepEqual(commands, [])
  api.open(true)
  assert.equal(api.state.busy, true)
  await flush()
  assert.deepEqual(api.state, off)
  assert.equal(await api.set('true'), false)
  const enabling = api.set(true)
  assert.equal(await api.set(true), false)
  assert.equal(await enabling, true)
  assert.deepEqual(api.state, on)
  assert.equal(await api.set(false), true)
  assert.deepEqual(api.state, off)
  api.open(false)
  assert.equal(await api.set(true), false)
  api.stop()
  assert.deepEqual(commands, ['status','on','off','stop'])
})

test('read-only, unavailable and failed operations never claim success', async () => {
  for (const [answer, readonly] of [[off,true], [null,false], [{...off,available:false,error:'无网络'},false]]) {
    const {api, commands} = mock(()=>answer, readonly)
    api.open(true)
    await flush()
    assert.equal(await api.set(true),false)
    if (!readonly) assert.ok(api.state.error)
    api.stop()
    assert.deepEqual(commands,['status','stop'])
  }
  const {api} = mock(()=>off)
  api.open(true)
  await flush()
  assert.equal(await api.set(true),false)
  assert.equal(api.state.enabled,false)
  assert.match(api.state.error,/未确认/)
  api.stop()
})

test('native helper only reads hotspot state and does not expose credentials', {skip:process.platform !== 'win32'}, () => {
  const result = spawnSync(path.resolve(__dirname,'../native/Hotspot.exe'),[],{
    windowsHide:true, input:'status\n', encoding:'utf8', timeout:10000,
  })
  assert.equal(result.status,0)
  const state = JSON.parse(result.stdout.trim())
  assert.deepEqual(Object.keys(state).sort(),Object.keys(off).sort())
  assert.equal(typeof state.available,'boolean')
  assert.ok(state.enabled===null || typeof state.enabled==='boolean')
  assert.equal(typeof state.clients,'number')
})
