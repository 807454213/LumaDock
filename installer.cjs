const fs = require('node:fs/promises')
const { createWriteStream } = require('node:fs')
const path = require('node:path')
const crypto = require('node:crypto')
const { pipeline } = require('node:stream/promises')
const { execFile, spawn } = require('node:child_process')
const { promisify } = require('node:util')
const { setTimeout: delay } = require('node:timers/promises')
const { releases, compare } = require('./updates.cjs')

async function download(next, file, progress, signal, request = fetch) {
  const url = releases + '/download/v' + next.version + '/LumaDock-' + next.version + '-win-x64.zip'
  if (!/^\d+\.\d+\.\d+$/.test(next.version) || next.download !== url ||
      !/^sha256:[0-9a-f]{64}$/.test(next.digest) || !Number.isSafeInteger(next.size) ||
      next.size < 1 || next.size > 512 * 1024 * 1024) throw Error('发行包信息或校验值不完整')
  const response = await request(url, { signal })
  if (!response.ok || !response.body) throw Error('下载失败，请稍后重试')
  const hash = crypto.createHash('sha256')
  let received = 0, previous = -1
  await pipeline(response.body, async function* (chunks) {
    for await (const chunk of chunks) {
      received += chunk.length
      if (received > next.size) throw Error('发行包大小异常')
      hash.update(chunk)
      const percent = Math.floor(received * 100 / next.size)
      if (previous !== percent) progress('正在下载', previous = percent)
      yield chunk
    }
  }, createWriteStream(file, { flags: 'wx' }), { signal })
  progress('正在校验', 100)
  if (received !== next.size || 'sha256:' + hash.digest('hex') !== next.digest) {
    throw Error('发行包校验失败，已取消更新')
  }
}

async function inspect(stage, version) {
  const app = path.join(stage, 'resources', 'app')
  const meta = JSON.parse(await fs.readFile(path.join(app, 'package.json'), 'utf8'))
  if (meta.name !== 'luma-dock' || meta.version !== version || meta.main !== 'main.cjs') {
    throw Error('发行包与目标版本不符')
  }
  for (const item of ['LumaDock.exe', 'locales/en-US.pak', 'resources/app/main.cjs',
    'resources/app/dist/index.html', 'resources/app/native/WindowHost.exe', 'resources/app/native/Updater.exe']) {
    const stat = await fs.stat(path.join(stage, item))
    if (!stat.isFile() || !stat.size) throw Error('发行包缺少必要文件')
  }
  return app
}

async function prepare(next, root, progress, signal) {
  if (compare(next.version, require('./package.json').version) <= 0) throw Error('需要更高的版本')
  const work = await fs.mkdtemp(path.join(root, '.luma-update-'))
  try {
    const zip = path.join(work, 'release.zip')
    const helper = path.join(work, 'Updater.exe')
    await fs.copyFile(path.join(__dirname, 'native/Updater.exe'), helper)
    await download(next, zip, progress, signal)
    progress('正在解压', 100)
    await promisify(execFile)(helper, ['extract'], { windowsHide: true, signal, timeout: 180000 })
    const app = await inspect(path.join(work, 'new'), next.version)
    await fs.unlink(zip)
    for (const name of ['personal.json', 'personal-icons']) {
      const local = path.join(root, 'resources/app', name)
      if (await fs.stat(local).catch(() => null)) {
        await fs.cp(local, path.join(app, name), { recursive: true })
      }
    }
    signal.throwIfAborted()
    return work
  } catch (error) {
    await fs.rm(work, { recursive: true, force: true, maxRetries: 3 }).catch(() => {})
    throw error
  }
}

async function handoff(work, signal) {
  const child = spawn(path.join(work, 'Updater.exe'), ['install', String(process.pid)], {
    cwd: work, detached: true, windowsHide: true, stdio: 'ignore',
  })
  let failed = false
  child.on('error', () => { failed = true })
  child.unref()
  for (let i = 0; i < 100; i++) {
    await delay(100)
    signal.throwIfAborted()
    if (failed || child.exitCode !== null) break
    if (await fs.stat(path.join(work, 'waiting')).catch(() => null)) {
      await fs.writeFile(path.join(work, 'commit'), 'install', { flag: 'wx' })
      return
    }
  }
  throw Error('无法启动更新助手')
}

module.exports = { prepare, handoff, download, inspect }
