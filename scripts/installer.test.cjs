const { test } = require('node:test')
const assert = require('node:assert/strict')
const fs = require('node:fs/promises')
const os = require('node:os')
const path = require('node:path')
const crypto = require('node:crypto')
const { execFile } = require('node:child_process')
const exec = require('node:util').promisify(execFile)
const { setTimeout: wait } = require('node:timers/promises')
const { download, inspect } = require('../installer.cjs')
const { releases } = require('../updates.cjs')

async function temp(t) {
  const root = await fs.mkdtemp(path.join(os.tmpdir(), 'luma-install-'))
  t.after(() => fs.rm(root, { recursive: true, force: true, maxRetries: 5 }))
  return root
}

test('download checks origin, SHA-256, size and cancellation', async t => {
  const dir = await temp(t)
  const data = Buffer.from('portable')
  const release = {
    version: '1.0.0', download: releases + '/download/v1.0.0/LumaDock-1.0.0-win-x64.zip',
    digest: 'sha256:' + crypto.createHash('sha256').update(data).digest('hex'), size: data.length,
  }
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
