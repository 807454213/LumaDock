const { test } = require('node:test')
const assert = require('node:assert/strict')
const path = require('node:path')
const { channel } = require('../devices.cjs')

const wait = ms => new Promise(resolve => setTimeout(resolve, ms))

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
