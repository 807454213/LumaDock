const { test } = require('node:test')
const assert = require('node:assert/strict')
const { latest, create, releases } = require('../updates.cjs')
const request = data => async () => ({
  ok: true, json: async () => ({ tag_name: 'v0.11.0', draft: false, prerelease: false, ...data }),
})

test('only stable tags and the official matching uploaded ZIP produce download links', async () => {
  const asset = { name: 'LumaDock-0.11.0-win-x64.zip', state: 'uploaded', size: 45, browser_download_url: 'https://example.org' }
  const release = await latest(request({ assets: [asset] }))
  assert.equal(release.download, releases + '/download/v0.11.0/' + asset.name)
  assert.equal(release.page, releases + '/tag/v0.11.0')
  assert.equal((await latest(request({ assets: [{ ...asset, size: 0 }] }))).download, null)
  for (const data of [{ draft: true }, { prerelease: true }, { tag_name: 'v1.0.0-beta' }, { tag_name: '../foo' }]) {
    await assert.rejects(latest(request(data)))
  }
  await assert.rejects(latest(async () => ({ ok: false, status: 403 })))
})

function fixture(t, options = {}) {
  const messages = []
  let version = '0.11.0'
  const api = create({
    current: '0.10.2', enabled: () => true, changed() {},
    check: async () => ({ version }), notify: (v, manual) => messages.push([v.version, manual]),
    ...options,
  })
  t.after(() => api.stop())
  return { api, messages, publish: v => { version = v; return api.run() } }
}

test('numeric versions, coalescing, reminder persistence and later releases', async t => {
  const { api, messages, publish } = fixture(t, { lastNotified: '0.11.0' })
  await publish('0.9.9')
  await publish('0.10.2')
  assert.equal(api.state.available, null)
  await publish('0.11.0')
  assert.equal(api.state.available.version, '0.11.0')
  assert.equal(messages.length, 0)
  const pending = publish('0.11.1')
  assert.equal(api.run(), pending)
  await pending
  await api.run()
  await publish('1.0.0')
  assert.deepEqual(messages, [['0.11.1', false], ['1.0.0', false]])
})

test('disabled reminders still allow manual checks, failures recover and shutdown is silent', async t => {
  let online = false
  const { api, messages } = fixture(t, { enabled: () => false, check: async () => {
    if (!online) throw Error('offline')
    return { version: '1.0.0' }
  } })
  assert.equal(api.run(), undefined)
  await api.run(true)
  assert.equal(api.state.failed, true)
  online = true
  await api.run(true)
  assert.equal(api.state.failed, false)
  assert.deepEqual(messages, [['1.0.0', true]])
  const other = fixture(t)
  const pending = other.api.run()
  other.api.stop()
  await pending
  assert.deepEqual(other.messages, [])
})

test('first check, retry, regular checks and opting out follow the configured intervals', async t => {
  t.mock.timers.enable({ apis: ['setTimeout'] })
  let calls = 0, enabled = true
  const { api, messages } = fixture(t, {
    enabled: () => enabled,
    check: async () => {
      if (++calls === 1) throw Error('offline')
      return { version: '1.0.0' }
    },
  })
  const advance = async ms => {
    t.mock.timers.tick(ms)
    await new Promise(resolve => setImmediate(resolve))
  }
  api.start()
  await advance(14999)
  assert.equal(calls, 0)
  await advance(1)
  assert.equal(calls, 1)
  await advance(30 * 60000)
  assert.equal(calls, 2)
  await advance(6 * 3600000)
  assert.equal(calls, 3)
  assert.deepEqual(messages, [['1.0.0', false]])
  enabled = false
  api.configure()
  await advance(6 * 3600000)
  assert.equal(calls, 3)
})

test('rate limits and API outages use the official release tag and matching ZIP checksum', async () => {
  const tag = 'v1.2.3'
  const name = 'LumaDock-1.2.3-win-x64.zip'
  const page = releases + '/tag/' + tag
  const asset = releases + '/download/' + tag + '/' + name
  const hash = 'A2'.repeat(32)
  async function check(status, options = {}) {
    return latest(async (url, init) => {
      if (url.startsWith('https://api.github.com/')) {
        if (!status) throw Error('timeout')
        return new Response(null, { status })
      }
      if (url === releases + '/latest') {
        assert.equal(init.redirect, 'manual')
        return new Response(null, { status:302, headers:{location:options.page ?? page} })
      }
      if (url === asset) {
        assert.equal(init.method, 'HEAD')
        return new Response(null, { headers:{'content-length':options.size ?? '1024'} })
      }
      assert.equal(url, asset + '.sha256')
      return new Response(options.checksum ?? (hash + '  ' + name + '\n'))
    })
  }
  for (const status of [403, 429, 503, 0]) {
    assert.deepEqual(await check(status), { version: '1.2.3', page, download:asset, size:1024, digest:'sha256:' + hash.toLowerCase() })
  }
  for (const other of ['https://example.org/tag/v1.2.3', page + '-rc1', page + '?external=1']) {
    await assert.rejects(check(403, {page:other}), /Invalid release redirect/)
  }
  for (const options of [{checksum:hash + '  other.zip'}, {checksum:'invalid'}, {size:'0'}]) {
    assert.deepEqual(await check(403, options), {version:'1.2.3', page, download:null})
  }
})
