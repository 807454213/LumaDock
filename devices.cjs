const { spawn } = require('node:child_process')
const { createInterface } = require('node:readline')
const path = require('node:path')

function channel(exe, args = [], { idleMs = 0, onEvent, onClose, tagged = false } = {}) {
  let child = null
  const queue = new Map()
  let sequence = 0
  let again = 0
  let avTimeouts = 0
  let idleTimer = null

  function clearIdle() {
    if (idleTimer) {
      clearTimeout(idleTimer)
      idleTimer = null
    }
  }

  function scheduleIdle(proc) {
    clearIdle()
    if (!idleMs || !proc || proc !== child || queue.size > 0) return
    idleTimer = setTimeout(() => retire(proc), idleMs)
    if (typeof idleTimer.unref === 'function') idleTimer.unref()
  }

  function retire(proc) {
    if (!proc || proc !== child || queue.size > 0) return
    clearIdle()
    child = null
    finish(proc)
  }

  function finish(proc) {
    try { proc.stdin.end() } catch {}
    const force = setTimeout(() => {
      try { proc.kill() } catch {}
    }, 1000)
    if (typeof force.unref === 'function') force.unref()
  }

  function close(proc, graceful = false) {
    if (!proc || proc !== child) return
    clearIdle()
    child = null
    if (graceful) finish(proc)
    else { try { proc.kill() } catch {} }
    again = Date.now() + 1500
    for (const done of queue.values()) done(null)
    queue.clear()
    onClose?.()
  }

  function start() {
    again = 0
    avTimeouts = 0
    const proc = (child = spawn(exe, args, {
      windowsHide: true,
      stdio: ['pipe', 'pipe', 'ignore'],
    }))
    proc.stdin.on('error', () => close(proc))
    proc.on('exit', () => close(proc)).on('error', () => close(proc))
    createInterface({ input: proc.stdout }).on('line', raw => {
      if (child !== proc) return
      let data
      try { data = JSON.parse(raw.replace(/^\uFEFF/, '')) }
      catch { return close(proc) }
      // A notification can arrive between any two replies, even during a write.
      if (onEvent && typeof data?.event === 'string') return onEvent(data.event, data)
      const id = tagged ? data?.id : queue.keys().next().value
      const done = queue.get(id)
      if (!done) return // Late reply from a timed-out lane.
      queue.delete(id)
      done(tagged ? data.result : data)
      scheduleIdle(proc)
    })
  }

  function ask(line, timeoutMs) {
    clearIdle()
    if (!child) {
      if (Date.now() < again) return Promise.resolve(null)
      start()
    }
    const proc = child
    const audio = tagged && line.startsWith('av ')
    return new Promise(resolve => {
      const fallbackMs = line === 'get' ? 7000 : line === 'radios' ? 10000 : 20000
      const id = ++sequence
      const timeout = setTimeout(() => {
        if (proc !== child) return
        // A timed-out radio prompt must not kill a concurrent audio request.
        if (!tagged) return close(proc)
        if (audio && ++avTimeouts >= 2) {
          // Settle both lanes without replaying writes. Only replies from
          // the replacement process may service subsequent requests.
          close(proc)
          start()
          scheduleIdle(child)
          return
        }
        queue.delete(id)
        resolve(null)
        scheduleIdle(proc)
      }, timeoutMs ?? fallbackMs)
      queue.set(id, value => {
        clearTimeout(timeout)
        if (audio) avTimeouts = 0
        resolve(value)
      })
      proc.stdin.write((tagged ? id + ' ' : '') + line + '\n')
    })
  }

  return {
    ask,
    stop: () => close(child),
    finish: () => close(child, true),
    release: () => retire(child),
  }
}

const folder = path.join(__dirname, 'native')
const controlsExe = path.join(folder, 'Controls.exe')
const initial = {
  volume: null,
  muted: null,
  brightness: null,
  wifi: null,
  bluetooth: null,
  awake: false,
}

// Two independent serial lanes share one transport. Replies may arrive in either order.
function controlLanes(refreshRadio) {
  const pipe = channel(controlsExe, ['--dual'], {
    tagged: true,
    onEvent(type) { if (type === 'radios') refreshRadio() },
  })
  return lane => ({
    ask: (cmd, ms) => pipe.ask(lane + ' ' + cmd, ms ?? (cmd === 'get' ? 7000 : 20000)),
    stop: pipe.stop,
  })
}

function controller({ powerSaveBlocker, notify, onVolumeChange, readonly = false, factory }) {
  factory ??= controlLanes(() => update('radio'))
  const helpers = { av: factory('av'), radio: factory('radio') }
  const state = { ...initial }
  const busy = new Set()
  const pending = new Map()
  let blocker = null
  let stopped = false
  let timer = null
  let panel = null
  let radioTicks = 0

  function emit() {
    if (!stopped) notify({ ...state })
  }

  async function update(slot, cmd) {
    if (stopped) return
    const readCmd = slot === 'av' ? 'get' : 'radios'
    cmd = cmd || readCmd
    if (busy.has(slot)) {
      if (cmd !== readCmd) pending.get(slot).set(cmd.split(' ')[0], cmd)
      return
    }
    busy.add(slot)
    pending.set(slot, new Map())
    try {
      do {
        const controls = helpers[slot]
        // WinRT can take 8 s to enumerate, 15 s for permission and 15 s per target.
        const timeout = slot === 'radio' ? (cmd === 'radios' ? 10000 : 60000) : undefined
        let data = await controls.ask(cmd, timeout)
        if (slot === 'radio' && cmd !== 'radios' && data && !data.error) {
          await new Promise(resolve => setTimeout(resolve, 650))
          if (stopped) return
          data = await controls.ask('radios', 10000)
        }
        if (stopped) return
        const previousVolume = state.volume
        const keys = slot === 'av' ? ['volume', 'muted'] : ['wifi', 'bluetooth']
        const changed = keys.some(key => state[key] !== (data?.[key] ?? null))
        for (const key of keys) state[key] = data?.[key] ?? null
        if (cmd !== readCmd) {
          const [key, value] = cmd.split(' ')
          const actual = state[key === 'mute' ? 'muted' : key]
          const mismatch =
            actual == null ||
            Math.abs(Number(actual) - Number(value)) > (typeof actual === 'number' ? 1 : 0)
          state.error = mismatch ? data?.error || '系统未应用更改，请检查设备权限。' : null
          if (key === 'volume' && !mismatch && !data?.error && state.muted === false &&
              actual > 0 && actual !== previousVolume) {
            onVolumeChange?.(actual)
          }
        }
        if (changed || cmd !== readCmd) emit()
        const next = pending.get(slot).entries().next().value
        cmd = next?.[1]
        if (next) pending.get(slot).delete(next[0])
      } while (cmd)
    } finally {
      busy.delete(slot)
    }
  }

  function read() {
    radioTicks = 0
    update('av', 'get')
    update('radio', 'radios')
  }

  function set({ key, value } = {}) {
    if (readonly || stopped) return false
    if (key === 'awake' && typeof value === 'boolean') {
      if (value && !blocker) blocker = powerSaveBlocker.start('prevent-display-sleep')
      if (!value && blocker) {
        powerSaveBlocker.stop(blocker)
        blocker = null
      }
      state.awake = value
      state.error = null
      emit()
      return true
    }
    if (!Object.hasOwn(initial, key) || state[key] == null) return false
    if (key === 'brightness' || key === 'brightnessWritable') return false
    if (key === 'volume') {
      if (!Number.isFinite(value)) return false
      value = Math.max(0, Math.min(100, Math.round(value)))
    } else if (typeof value !== 'boolean') {
      return false
    }
    const slot = key === 'wifi' || key === 'bluetooth' ? 'radio' : 'av'
    update(slot, (key === 'muted' ? 'mute' : key) + ' ' + Number(value))
    return true
  }

  return {
    state,
    read,
    set,
    open(mode) {
      panel = mode
      if (mode) read()
    },
    start() {
      if (stopped || timer) return
      read()
      timer = setInterval(() => {
        update('av')
        // Native StateChanged covers external toggles. Reconcile hot-plugged radios too.
        if (++radioTicks >= 6 || ['controls', 'wifi', 'bluetooth'].includes(panel)) {
          radioTicks = 0
          update('radio')
        }
      }, 5000)
    },
    stop() {
      stopped = true
      clearInterval(timer)
      for (const helper of Object.values(helpers)) helper.stop()
      if (blocker) powerSaveBlocker.stop(blocker)
    },
  }
}

module.exports = { controller, channel }
