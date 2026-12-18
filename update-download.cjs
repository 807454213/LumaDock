const fs = require('node:fs/promises')
const { createReadStream } = require('node:fs')
const path = require('node:path')
const crypto = require('node:crypto')
const { setTimeout: delay } = require('node:timers/promises')
const { releases } = require('./updates.cjs')

const partSize = 4 * 1024 * 1024
const concurrency = 3

function validate(next) {
  const url = releases + '/download/v' + next.version + '/LumaDock-' + next.version + '-win-x64.zip'
  if (!/^\d{1,8}\.\d{1,8}\.\d{1,8}$/.test(next.version) || next.download !== url ||
      !/^sha256:[0-9a-f]{64}$/.test(next.digest) || !Number.isSafeInteger(next.size) ||
      next.size < 1 || next.size > 512 * 1024 * 1024) throw Error('发行包信息或校验值不完整')
}

// Only the portable installation's download cache survives the temporary extraction directory.
async function plan(next, root, prepare) {
  validate(next)
  const dir = path.join(root, '.luma-downloads')
  const key = [next.version, next.size, next.digest.slice(7)].join('-') + '-'
  if (prepare) await fs.mkdir(dir, { recursive: true })
  const info = await fs.lstat(dir).catch(err => {
    if (err.code !== 'ENOENT') throw err
  })
  if (!info) return []
  if (!info.isDirectory()) throw Error('更新缓存目录异常')
  const names = new Set(await fs.readdir(dir))
  const parts = []
  for (let start = 0; start < next.size; start += partSize) {
    const end = Math.min(start + partSize, next.size) - 1
    const name = key + start + '.part'
    const file = path.join(dir, name)
    let bytes = 0
    if (names.delete(name)) {
      const saved = await fs.lstat(file)
      if (!saved.isFile() || saved.nlink !== 1) throw Error('更新缓存文件异常')
      if (saved.size <= end + 1 - start) bytes = saved.size
      else if (prepare) await fs.unlink(file)
    }
    parts.push({ start, end, file, bytes })
  }
  // Drop superseded assets only when a new download is explicitly started.
  if (prepare) for (const name of names) {
    if (/^\d+\.\d+\.\d+-\d+-[a-f0-9]{64}-\d+\.part$/.test(name)) {
      await fs.unlink(path.join(dir, name)).catch(() => {})
    }
  }
  return parts
}

const totalBytes = parts => parts.reduce((sum, part) => sum + part.bytes, 0)
async function savedBytes(next, root) {
  return totalBytes(await plan(next, root, false))
}

async function* joinParts(parts) {
  for (const part of parts) yield* createReadStream(part.file)
}

async function verify(next, file, chunks, signal, onBytes) {
  const hash = crypto.createHash('sha256')
  const output = await fs.open(file, 'wx')
  let received = 0, valid = false
  try {
    for await (const chunk of chunks) {
      signal.throwIfAborted()
      received += chunk.length
      if (received > next.size) throw Error('发行包大小异常')
      hash.update(chunk)
      await output.writeFile(chunk)
      onBytes?.(received)
    }
    signal.throwIfAborted()
    if (received !== next.size || 'sha256:' + hash.digest('hex') !== next.digest) {
      throw Object.assign(Error('发行包校验失败，已取消更新'), { code: 'ERR_INTEGRITY' })
    }
    valid = true
  } finally {
    await output.close()
    if (!valid) await fs.unlink(file)
  }
}

// Sample the combined byte count, starting at the saved offset. A clock also
// updates the estimate when the percentage is unchanged or the network stalls.
function trackProgress(size, saved, progress, signal, now) {
  let received = saved, label, previous, resumable = true
  let lastData = now(), speed = null
  const samples = [{ at: lastData, bytes: saved }]

  function publish(sampled = false) {
    if (signal.aborted) return
    const percent = Math.floor(received * 100 / size)
    const sameStage = previous?.percent === percent && previous.label === label
    if (sameStage && !sampled) return
    const remaining = speed ? Math.ceil((size - received) / speed) : null
    if (sameStage && previous.received === received && previous.speed === speed && previous.remaining === remaining) return
    previous = { percent, label, received, speed, remaining }
    progress(label, percent, resumable, received < size
      ? { receivedBytes: received, totalBytes: size, bytesPerSecond: speed, remainingSeconds: remaining } : undefined)
  }

  function sample() {
    const at = now()
    if (at - lastData >= 3000) {
      speed = 0
      samples.length = 0
    } else {
      while (samples.length > 1 && samples[1].at <= at - 5000) samples.shift()
      const elapsed = at - samples[0].at
      const bytes = received - samples[0].bytes
      if (elapsed > 0 && bytes > 0) speed = Math.max(1, Math.round(bytes * 1000 / elapsed))
    }
    samples.push({ at, bytes: received })
    publish(true)
  }

  function report(text, bytes = received, canResume = resumable) {
    if (bytes < received || canResume !== resumable) {
      // Switching to a whole ZIP or restarting it discards the previous baseline.
      lastData = now()
      samples.length = 0
      samples.push({ at: lastData, bytes })
      speed = null
    }
    if (bytes > received) lastData = now()
    received = bytes
    label = text
    resumable = canResume
    publish()
  }

  const timer = setInterval(sample, 500)
  return { report, stop: () => clearInterval(timer) }
}

async function download(next, file, progress, signal, request = fetch, {
  root = path.dirname(file), idleMs = 30000, retryMs = 1000, now = () => performance.now(),
} = {}) {
  signal.throwIfAborted()
  const parts = await plan(next, root, true)
  const stop = new AbortController()
  const running = AbortSignal.any([signal, stop.signal])
  const saved = totalBytes(parts)
  const label = saved ? '正在续传' : '正在分段下载'
  const { report, stop: stopProgress } = trackProgress(next.size, saved, progress, running, now)

  let parallel
  async function transfer(part, attempt, timer) {
    const start = part.start + part.bytes, end = part.end
    const headers = { Range: `bytes=${start}-${end}`, 'Accept-Encoding': 'identity' }
    const response = await request(next.download, { signal: attempt, headers })
    timer.refresh()
    const range = 'bytes ' + start + '-' + end + '/' + next.size
    if (response.status === 200 && !parallel && response.body) {
      // A proxy can strip Range. A complete response must never be appended to a partial file.
      report('正在整包下载', 0, false)
      await verify(next, file, response.body, attempt, bytes => {
        timer.refresh()
        report('正在整包下载', bytes, false)
      })
      return true
    }
    if (response.status !== 206 || !response.body || response.headers.get('content-range') !== range) {
      const { status } = response
      if (status === 408 || status === 429 || status >= 500) {
        throw Object.assign(Error('服务器暂时无法下载'), { retryable: true })
      }
      throw Error('下载分段响应异常，请重新检查更新。')
    }
    // Start the other workers on the first valid 206, even when its body is slow.
    parallel ??= Promise.all(Array.from({ length: concurrency - 1 }, worker))
    const out = await fs.open(part.file, 'a')
    let offset = start
    try {
      for await (const chunk of response.body) {
        attempt.throwIfAborted()
        timer.refresh()
        offset += chunk.length
        if (offset > end + 1) throw Error('下载分段长度异常')
        await out.writeFile(chunk)
        part.bytes += chunk.length
        report(label, totalBytes(parts), true)
      }
      if (offset !== end + 1) throw Object.assign(Error('下载分段不完整'), { retryable: true })
    } finally { await out.close() }
  }

  async function getPart(part) {
    for (let retry = 0; ; retry++) {
      running.throwIfAborted()
      const idle = new AbortController()
      const attempt = AbortSignal.any([running, idle.signal])
      const timer = setTimeout(() => idle.abort(), idleMs)
      try {
        return await transfer(part, attempt, timer)
      } catch (err) {
        running.throwIfAborted()
        if (!idle.signal.aborted && !err.retryable && !(err instanceof TypeError) &&
            !['ECONNRESET', 'ETIMEDOUT', 'EAI_AGAIN', 'ENOTFOUND'].includes(err.code)) throw err
        if (part.start + part.bytes === part.end + 1) return
        if (retry === 4) throw Error('网络连接中断，请稍后重试。')
      } finally {
        clearTimeout(timer)
        idle.abort()
      }
      report('网络波动，正在重试 ' + (retry + 1) + '/4')
      await delay(retryMs * 2 ** retry, undefined, { signal: running })
    }
  }

  const pending = parts.filter(part => part.start + part.bytes <= part.end)
  async function worker() {
    try {
      while (pending.length) {
        if (await getPart(pending.shift())) return true
      }
    } catch (err) { stop.abort(err) }
  }
  async function transferAll() {
    try {
      report(label)
      const whole = await worker()
      await parallel
      running.throwIfAborted()
      return whole
    } finally {
      stopProgress()
    }
  }
  let discard = false
  try {
    const whole = await transferAll()
    progress('正在校验', 100)
    if (!whole) await verify(next, file, joinParts(parts), signal)
    discard = true
  } catch (err) {
    discard = err.code === 'ERR_INTEGRITY'
    throw err
  } finally {
    if (discard) await Promise.all(parts.map(part => fs.unlink(part.file).catch(() => {})))
  }
}

module.exports = { download, savedBytes }
