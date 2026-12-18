const { test } = require('node:test')
const assert = require('node:assert/strict')
const fs = require('node:fs/promises')
const os = require('node:os')
const path = require('node:path')
const crypto = require('node:crypto')
const http = require('node:http')
const { execFile } = require('node:child_process')
const exec = require('node:util').promisify(execFile)
const { setTimeout: wait } = require('node:timers/promises')
const { download, inspect, savedBytes } = require('../installer.cjs')
const { releases } = require('../updates.cjs')

async function temp(t) {
  const root = await fs.mkdtemp(path.join(os.tmpdir(), 'luma-install-'))
  t.after(() => fs.rm(root, { recursive: true, force: true, maxRetries: 5 }))
  return root
}

function asset(data) {
  return {
    version: '1.0.0', download: releases + '/download/v1.0.0/LumaDock-1.0.0-win-x64.zip',
    digest: 'sha256:' + crypto.createHash('sha256').update(data).digest('hex'), size: data.length,
  }
}

function rangeResponse(data, start, end) {
  return new Response(data.subarray(start, end + 1), {
    status: 206, headers: { 'Content-Range': `bytes ${start}-${end}/${data.length}` },
  })
}

test('the updater requests bounded ranges concurrently and assembles the verified ZIP in order', async t => {
  const dir = await temp(t)
  const data = crypto.randomBytes(13 * 1024 * 1024 + 37)
  const ranges = [], percents = []
  let active = 0, peak = 0
  const file = path.join(dir, 'release.zip')
  await download(asset(data), file, (_, percent) => percents.push(percent), new AbortController().signal,
    async (url, { headers }) => {
      const [, start, end] = /^bytes=(\d+)-(\d+)$/.exec(headers.Range).map(Number)
      ranges.push([start, end])
      peak = Math.max(peak, ++active)
      await wait(ranges.length % 2 ? 12 : 2)
      active--
      return rangeResponse(data, start, end)
    })
  assert.ok(peak > 1 && peak <= 3)
  let next = 0
  for (const [start, end] of ranges.sort((a, b) => a[0] - b[0])) {
    assert.equal(start, next)
    assert.ok(end - start < 4 * 1024 * 1024)
    next = end + 1
  }
  assert.equal(next, data.length)
  assert.deepEqual(percents, [...percents].sort((a, b) => a - b))
  assert.equal(percents.at(-1), 100)
  assert.deepEqual(await fs.readFile(file), data)
})

test('one slow first range does not hold back other ranges once the server confirms support', async t => {
  const dir = await temp(t)
  const data = Buffer.alloc(5 * 1024 * 1024)
  let releaseFirst
  const first = new ReadableStream({ start(controller) { releaseFirst = () => {
    controller.enqueue(data.subarray(0, 4194304))
    controller.close()
  } } })
  let blocked = false
  const timer = setTimeout(() => { blocked = true; releaseFirst() }, 600)
  t.after(() => clearTimeout(timer))
  await download(asset(data), path.join(dir, 'release.zip'), () => {}, new AbortController().signal,
    async (_, { headers }) => {
      if (headers.Range === 'bytes=0-4194303') {
        return new Response(first, { status: 206, headers: { 'Content-Range': 'bytes 0-4194303/5242880' } })
      }
      clearTimeout(timer)
      if (!blocked) releaseFirst()
      return rangeResponse(data, 4194304, data.length - 1)
    })
  assert.equal(blocked, false)
})

test('pausing inside a part preserves exact bytes across staging directories, even after reopening', async t => {
  const dir = await temp(t)
  const data = crypto.randomBytes(200000)
  const release = asset(data)
  const first = await fs.mkdtemp(path.join(dir, '.luma-update-'))
  const second = await fs.mkdtemp(path.join(dir, '.luma-update-'))
  const ctl = new AbortController()
  const prefix = 65432
  const body = new ReadableStream({
    start(controller) {
      controller.enqueue(data.subarray(0, prefix))
      controller.enqueue(data.subarray(prefix))
      controller.close()
    },
  })
  await assert.rejects(download(release, path.join(first, 'release.zip'), (_, pct) => {
    if (pct) ctl.abort()
  }, ctl.signal, async () => new Response(body, {
    status: 206, headers: { 'Content-Range': 'bytes 0-199999/200000' },
  }), { root: dir }), { name: 'AbortError' })
  await fs.rm(first, { recursive: true })
  assert.equal(await savedBytes(release, dir), prefix)
  assert.equal(await savedBytes(asset(crypto.randomBytes(data.length)), dir), 0)
  const file = path.join(second, 'release.zip')
  await download(release, file, () => {}, new AbortController().signal, async (url, options) => {
    assert.equal(options.headers.Range, 'bytes=65432-199999')
    return rangeResponse(data, prefix, data.length - 1)
  }, { root: dir })
  assert.deepEqual(await fs.readFile(file), data)
  assert.equal(await savedBytes(release, dir), 0)
})

test('resume speed excludes cached bytes, updates below one percent and drops the estimate during a stall', async t => {
  const dir = await temp(t)
  const data = Buffer.alloc(100000)
  const release = asset(data)
  const file = path.join(dir, 'release.zip')
  const pause = new AbortController()
  const headers = start => new Headers({ 'Content-Range': 'bytes ' + start + '-99999/100000' })
  await assert.rejects(download(release, file, (_, pct) => {
    if (pct === 40) pause.abort()
  }, pause.signal, async () => new Response(data.subarray(0, 40000), { status: 206, headers: headers(0) })),
  { name: 'AbortError' })

  let time = 0
  t.mock.timers.enable({ apis: ['setInterval'] })
  function tick() {
    time += 500
    t.mock.timers.tick(500)
  }
  const events = []
  function checkStats(receivedBytes, bytesPerSecond, remainingSeconds) {
    assert.deepEqual(events.at(-1).stats, { receivedBytes, totalBytes: data.length, bytesPerSecond, remainingSeconds })
  }
  async function* body() {
    checkStats(40000, null, null)
    yield data.subarray(40000, 40200)
    tick()
    assert.equal(events.at(-1).pct, 40)
    checkStats(40200, 400, 150)
    yield data.subarray(40200, 40600)
    tick()
    checkStats(40600, 600, 99)
    // The byte count still advances when percent, speed and ETA are unchanged.
    yield data.subarray(40600, 40900)
    tick()
    assert.equal(events.at(-1).pct, 40)
    checkStats(40900, 600, 99)
    for (let i = 0; i < 6; i++) tick()
    checkStats(40900, 0, null)
    yield data.subarray(40900, 41900)
    tick()
    checkStats(41900, 2000, 30)
    yield data.subarray(41900)
  }
  await download(release, file, (label, pct, _, stats) => events.push({ label, pct, stats }),
    new AbortController().signal, async () => ({ status: 206, headers: headers(40000), body: body() }),
    { now: () => time })
  const count = events.length
  for (let i = 0; i < 6; i++) tick()
  assert.equal(events.length, count)
  assert.deepEqual(events.at(-1), { label: '正在校验', pct: 100, stats: undefined })
})

test('transient HTTP failure and a stalled body retry at the last byte, but slow active traffic continues', { timeout: 8000 }, async t => {
  const dir = await temp(t)
  const data = Buffer.from('0123456789')
  const ranges = [], events = []
  const server = http.createServer((req, res) => {
    ranges.push(req.headers.range)
    if (ranges.length === 1) return res.writeHead(503).end()
    if (ranges.length === 2) {
      res.writeHead(206, { 'Content-Range': 'bytes 0-9/10' })
      res.write('012')
      return // stall until the idle timeout closes the connection
    }
    res.writeHead(206, { 'Content-Range': 'bytes 3-9/10' })
    let index = 3
    const timer = setInterval(() => {
      res.write(data.subarray(index, ++index))
      if (index === data.length) res.end()
    }, 95)
    res.on('close', () => clearInterval(timer))
  })
  await new Promise(resolve => server.listen(0, '127.0.0.1', resolve))
  t.after(() => { server.closeAllConnections(); server.close() })
  const url = 'http://127.0.0.1:' + server.address().port
  const file = path.join(dir, 'release.zip')
  await download(asset(data), file, label => events.push(label), AbortSignal.timeout(6000),
    (_, options) => fetch(url, options), { idleMs: 350, retryMs: 5 })
  assert.deepEqual(ranges, ['bytes=0-9', 'bytes=0-9', 'bytes=3-9'])
  assert.ok(events.some(label => label.includes('重试')))
  assert.deepEqual(await fs.readFile(file), data)
})

test('a replaced asset starts at zero, drops stale segments and leaves unrelated files alone', async t => {
  const dir = await temp(t)
  const file = path.join(dir, 'release.zip')
  const original = asset(Buffer.from('original'))
  const replacement = Buffer.from('replaced')
  const ctl = new AbortController()
  await assert.rejects(download(original, file, (_, percent) => {
    if (percent) ctl.abort()
  }, ctl.signal, async () => new Response('ori', {
    status: 206, headers: { 'Content-Range': 'bytes 0-7/8' },
  })), { name: 'AbortError' })
  const other = path.join(dir, '.luma-downloads', 'other.part')
  await fs.writeFile(other, 'keep')
  assert.equal(await savedBytes(original, dir), 3)
  await download(asset(replacement), file, () => {}, new AbortController().signal, async (_, { headers }) => {
    assert.equal(headers.Range, 'bytes=0-7')
    return rangeResponse(replacement, 0, 7)
  })
  assert.equal(await savedBytes(original, dir), 0)
  assert.equal(await fs.readFile(other, 'utf8'), 'keep')
  assert.deepEqual(await fs.readFile(file), replacement)
})

test('a proxy ignoring Range returns one complete ZIP instead of appending to saved bytes', async t => {
  const dir = await temp(t)
  const data = Buffer.from('portable')
  const file = path.join(dir, 'release.zip')
  const myRelease = asset(data)
  const ctl = new AbortController()
  const partial = async () => new Response(data.subarray(0, 3), {
    status: 206, headers: { 'Content-Range': 'bytes 0-7/8' },
  })
  await assert.rejects(download(myRelease, file, (_, pct) => {
    if (pct) ctl.abort()
  }, ctl.signal, partial), { name: 'AbortError' })
  let calls = 0
  await download(myRelease, file, () => {}, new AbortController().signal, async (_, options) => {
    assert.equal(options.headers.Range, 'bytes=3-7')
    calls++
    return new Response(data)
  })
  assert.equal(calls, 1)
  assert.deepEqual(await fs.readFile(file), data)
  assert.equal(await savedBytes(myRelease, dir), 0)
})

test('whole ZIP fallback resets the rate and clears old segments on a failed integrity check', async t => {
  const dir = await temp(t)
  const data = Buffer.from('portable')
  const file = path.join(dir, 'release.zip')
  const release = asset(data)
  const ctl = new AbortController()
  await assert.rejects(download(release, file, (_, percent) => {
    if (percent) ctl.abort()
  }, ctl.signal, async () => new Response('por', {
    status: 206, headers: { 'Content-Range': 'bytes 0-7/8' },
  })), { name: 'AbortError' })
  assert.equal(await savedBytes(release, dir), 3)
  let time = 0
  t.mock.timers.enable({ apis: ['setInterval'] })
  const events = []
  async function* body() {
    yield Buffer.from('si')
    time += 500
    t.mock.timers.tick(500)
    assert.deepEqual(events.at(-1), [25, false, {
      receivedBytes: 2, totalBytes: 8, bytesPerSecond: 4, remainingSeconds: 2,
    }])
    yield Buffer.from('gnal!!')
  }
  await assert.rejects(download(release, file, (_, ...event) => events.push(event),
    new AbortController().signal, async () => ({ status: 200, body: body() }), { now: () => time }), /校验/)
  assert.equal(await savedBytes(release, dir), 0)
})

test('wrong ranges, oversized segments and bad hashes never produce a ZIP or poison the next attempt', async t => {
  const dir = await temp(t)
  const data = Buffer.from('portable')
  const release = asset(data)
  const file = path.join(dir, 'release.zip')
  for (const [range, body] of [['bytes 1-8/9', data], ['bytes 0-7/8', 'oversized'], ['bytes 0-7/8', 'corrupt!']]) {
    await assert.rejects(download(release, file, () => {}, new AbortController().signal, async () =>
      new Response(body, { status: 206, headers: { 'Content-Range': range } })), /分段|校验/)
    await assert.rejects(fs.access(file), { code: 'ENOENT' })
    assert.equal(await savedBytes(release, dir), 0)
  }
  await download(release, file, () => {}, new AbortController().signal, async () => rangeResponse(data, 0, 7))
  assert.deepEqual(await fs.readFile(file), data)
})

test('failed retries are bounded, retain partial data and can be cancelled during backoff', async t => {
  const dir = await temp(t)
  const release = asset(Buffer.from('portable'))
  const file = path.join(dir, 'release.zip')
  const attempts = []
  const request = async (_, { headers }) => {
    attempts.push(headers.Range)
    if (attempts.length === 1) return new Response('por', { status: 206, headers: { 'Content-Range': 'bytes 0-7/8' } })
    return new Response(null, { status: 502 })
  }
  await assert.rejects(download(release, file, () => {}, new AbortController().signal, request, { retryMs: 1 }), /网络/)
  assert.deepEqual(attempts, ['bytes=0-7', ...Array(4).fill('bytes=3-7')])
  assert.equal(await savedBytes(release, dir), 3)
  const ctl = new AbortController()
  await assert.rejects(download(release, file, label => {
    if (label.includes('重试')) ctl.abort()
  }, ctl.signal, request), { name: 'AbortError' })
  assert.equal(attempts.length, 6)
  assert.equal(await savedBytes(release, dir), 3)
})

test('download checks origin, SHA-256, size and cancellation', async t => {
  const dir = await temp(t)
  const data = Buffer.from('portable')
  const release = asset(data)
  const events = []
  const run = (name, changes, signal = new AbortController().signal) => download(
    { ...release, ...changes }, path.join(dir, name), (label, pct) => events.push(pct), signal,
    async () => new Response(data))
  await run('ok', {})
  assert.equal(events.at(-1), 100)
  assert.deepEqual(await fs.readFile(path.join(dir, 'ok')), data)
  await assert.rejects(run('bad', { digest: 'sha256:' + '0'.repeat(64) }))
  await assert.rejects(run('truncated', { size: 100 }))
  await assert.rejects(run('external', { download: 'https://example.com/file' }))
  await assert.rejects(run('abort', {}, AbortSignal.abort()))
  await fs.mkdir(path.join(dir, 'resources/app'), { recursive: true })
  await fs.writeFile(path.join(dir, 'resources/app/package.json'), JSON.stringify({name:'luma-dock', version:'0.1.0', main:'main.cjs'}))
  await assert.rejects(inspect(dir, '1.0.0'), /版本/)
})

test('native installer restarts in place and restores previous files on a failed launch', { skip: process.platform !== 'win32' }, async t => {
  const root = await temp(t)
  const source = path.join(root, 'fixture.cs')
  const exe = path.join(root, 'LumaDock.exe')
  await fs.writeFile(source, [
    'using System.IO; class App { static void Main(string[] a) {',
    'if (a[0] == "--luma-rollback") File.WriteAllText("rollback", "ok");',
    'else if (File.Exists("resources/app/valid")) {',
    'File.WriteAllText(Path.Combine(a[0].Split((char)61)[1],"started"), "ok"); System.Threading.Thread.Sleep(600); } } }'
  ].join('\n'))
  await exec(path.join(process.env.WINDIR, 'Microsoft.NET/Framework64/v4.0.30319/csc.exe'),
    ['/nologo','/target:winexe','/out:' + exe,source])
  for (const valid of [true, false]) {
    const work = await fs.mkdtemp(path.join(root, '.luma-update-'))
    const stage = path.join(work, 'new')
    await fs.copyFile(path.resolve(__dirname, '../native/Updater.exe'), path.join(work, 'Updater.exe'))

    for (const dir of [root, stage]) {
      await fs.mkdir(path.join(dir, 'locales'), { recursive: true })
      await fs.mkdir(path.join(dir, 'resources/app'), { recursive: true })
    }
    await fs.copyFile(exe, path.join(stage, 'LumaDock.exe'))
    await fs.writeFile(path.join(root, 'resources/app/original'), 'old')
    if (valid) await fs.writeFile(path.join(stage, 'resources/app/valid'), 'new')
    await fs.writeFile(path.join(work, 'commit'), 'install')
    const parent = execFile(process.execPath, ['-e', 'setTimeout(()=>{},15000)'])
    const finished = exec(path.join(work, 'Updater.exe'), ['install',String(parent.pid)], { timeout: 20000 })
    try {
      for (let i=0;i<100 && !await fs.stat(path.join(work, 'waiting')).catch(()=>null);i++) await wait(50)
    } finally { parent.kill() }
    await finished
    await wait(800)
    if (valid) {
      await fs.access(path.join(work, 'started'))
      await fs.access(path.join(work, 'previous/resources/app/original'))
    } else {
      await fs.access(path.join(root, 'rollback'))
      await fs.access(path.join(root, 'resources/app/original'))
    }
  }
})
