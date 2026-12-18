const path = require('node:path')
const { isDeepStrictEqual } = require('node:util')
const { channel } = require('./devices.cjs')

const programs = {
  volume: 'Audio',
  brightness: 'Displays',
  battery: 'PowerMode',
}
const IDLE_MS = 45000
const DISPLAY_IDLE_MS = 6500
const BACKGROUND_READ_MS = 90000

function shouldWatchBrightness(prefs, tucked) {
  if (!prefs.top || tucked) return false
  const { hidden } = prefs.barLayout
  return (prefs.brightnessPercent && !hidden.includes('brightness')) ||
    (prefs.centerClock && prefs.clockStatus && !hidden.includes('calendar'))
}

const BRIGHTNESS_ERRORS = {
  'not-found': '显示器已断开，请刷新列表。',
  'not-writable': '显示器未开放亮度控制。',
  'readback-failed': '更改后无法读取亮度。',
  'write-failed': '未能写入亮度，请检查显示器控制权限。',
  'display-query-failed': '无法读取显示器信息。',
}

function create({ notify, onInputLevel = () => {}, readonly = false, factory = channel, watchBrightness = () => true }) {
  const state = {}
  const helpers = {}
  const pending = {}
  const working = new Set()
  let closed = false
  let timer = null
  let backgroundRead = null
  let tick = 0
  let visible = null
  let inputPage = false
  let mixerPage = false
  let peakBusy = false
  let peakLease = null
  let peakTimer = null
  let peakId = null
  let lastPeak

  function stopPeak(release = true) {
    if (!peakLease) return
    clearTimeout(peakLease)
    clearInterval(peakTimer)
    peakLease = null
    peakId = null
    lastPeak = undefined
    if (release) helpers.volume.ask('stop-peak', 1500).catch(() => {})
  }

  function watchInput(id) {
    if (readonly || closed || !inputPage) return false
    const current = state.volume?.inputs?.find(item => item.active)
    if (!current || id !== current.id || current.muted) return false
    if (peakId !== id) stopPeak()
    // Release the stream even if the renderer stops responding while still visible.
    if (peakLease) peakLease.refresh()
    else {
      peakId = id
      peakLease = setTimeout(stopPeak, 2200)
      peakTimer = setInterval(samplePeak, 50)
      samplePeak()
    }
    return true
  }

  async function samplePeak() {
    if (peakBusy || closed || !peakLease || working.has('volume')) return
    peakBusy = true
    const lease = peakLease
    let value
    try { value = await helpers.volume.ask('peak', 1500) } catch {}
    peakBusy = false
    if (lease !== peakLease || closed) return
    // Fast attack, short decay. Only send a number when the displayed level changes.
    const next = Number.isInteger(value) && value >= 0 && value <= 100
      ? Math.max(value, Math.floor((lastPeak || 0) * 0.72)) : null
    if (next !== lastPeak) {
      lastPeak = next
      onInputLevel(peakId, next)
    }
  }

  function stopPolling() {
    if (timer) {
      clearInterval(timer)
      timer = null
    }
  }

  function startPolling() {
    stopPolling()
    if (closed || !visible) return
    tick = 0
    timer = setInterval(() => {
      tick++
      if (visible === 'volume') run({ mode: 'volume' })
      if (visible === 'battery' && tick % 3 === 0) run({ mode: 'battery' })
      if ((visible === 'brightness' || visible === 'controls') && tick % 3 === 0) {
        run({ mode: 'brightness' })
      }
    }, 1600)
  }

  async function drain(mode) {
    if (working.has(mode) || closed) return
    working.add(mode)
    try {
      const helper = (helpers[mode] ??= factory(
        path.join(__dirname, 'native', programs[mode] + '.exe'),
        [],
        { idleMs: mode === 'brightness' ? DISPLAY_IDLE_MS : IDLE_MS },
      ))
      while (pending[mode].size && !closed) {
        const [key, req] = pending[mode].entries().next().value
        pending[mode].delete(key)
        if (mode === 'volume') {
          if (req.action.startsWith('app-') || (mixerPage && req.action === 'list')) req.page = 'mixer'
          else if (inputPage) req.page = 'input'
        }
        let result
        try {
          result = await helper.ask(JSON.stringify(req), mode === 'brightness' ? 15000 : 8000)
        } catch {}
        if (closed) return
        // A one-off background query has no follow-up traffic. Interactive
        // reads and wheel writes retain the warm 6.5 s channel.
        if (mode === 'brightness' && req.action === 'list' && !pending[mode].size &&
            visible !== 'brightness' && visible !== 'controls') helper.release?.()
        if (req.page === 'mixer') {
          if (!mixerPage) continue
          if (!Array.isArray(result?.sessions)) result = { sessions: [], mixerError: '无法读取应用音量，请刷新重试。' }
          const next = { ...state.volume, sessions: result.sessions, mixerError: result.mixerError }
          if (req.action !== 'list' || !isDeepStrictEqual(next, state.volume)) {
            state.volume = next
            notify(mode, req.action)
          }
          continue
        }
        if (!result || (mode !== 'battery' && !Array.isArray(result.items))) {
          result = { items: [], error: '暂时无法读取设备，请刷新重试。' }
        }
        if (mode === 'brightness' && result.error) {
          result.error =
            BRIGHTNESS_ERRORS[result.error] || '未能确认目标亮度，已重新读取显示器。'
        }
        if (mode === 'volume' && !Array.isArray(result.inputs)) {
          result.inputs = []
          result.inputError = result.inputError || result.error || '无法读取输入设备，请刷新重试。'
        }
        if (mode === 'volume' && peakLease && !result.inputs.some(i => i.active && !i.muted && i.id === peakId)) {
          // A normal device list already released the old native stream and may
          // have armed a different default. Do not clear the new target.
          stopPeak(!!result.inputError)
        }
        if (mode === 'volume' && req.action === 'mute-input') {
          const active = result.inputs.find(i => i.active && i.id === req.id)
          if (req.page === 'input' && active?.muted !== req.value && !result.inputError) result.inputError = '未能确认麦克风静音状态，请重试。'
        }
        if (mode === 'volume' && ['select', 'select-input'].includes(req.action)) {
          const input = req.action === 'select-input'
          const items = input ? result.inputs : result.items
          const error = input ? 'inputError' : 'error'
          if (!result[error] && !items.some(item => item.id === req.id && item.active)) {
            result[error] = input ? '默认输入没有切换，请确认设备仍然在线。' : '默认输出没有切换，请确认设备仍然在线。'
          }
        }
        // Relative changes are verified in Displays.exe against its fresh reading.
        if (mode === 'brightness' && req.action === 'set' && !result.error) {
          const target = result.items.find(item => item.id === req.id)
          if (target?.value == null || Math.abs(target.value - req.value) > 2) {
            result.error = '显示器没有应用目标亮度，已显示回读值。'
          }
        }
        // Keep explicit write confirmations, even if a slider ended where it began.
        if (req.action === 'list' && isDeepStrictEqual(result, state[mode])) continue
        state[mode] = result
        notify(mode, req.action)
      }
    } finally {
      working.delete(mode)
    }
  }

  function run({ mode, action = 'list', id, value, delta } = {}) {
    if (closed || !Object.hasOwn(programs, mode)) return false
    const queue = (pending[mode] ??= new Map())
    if (mode === 'brightness' && action === 'adjust') {
      if (readonly || !Number.isInteger(delta) || !delta || Math.abs(delta) > 100) return false
      // Keep the first write responsive and coalesce ticks arriving during DDC/WMI I/O.
      const sum = (queue.get('adjust')?.delta || 0) + delta
      if (sum) queue.set('adjust', { action, delta: Math.max(-100, Math.min(100, sum)) })
      else queue.delete('adjust')
      drain(mode)
      return true
    }
    const req = { action }
    if (action !== 'list') {
      if (readonly || typeof id !== 'string') return false
      if (mode === 'battery') {
        const data = state.battery
        if (!data?.schemeId) return false
        if (action === 'mode') {
          if (!data.profile || data.saver || !['efficiency', 'balanced', 'performance'].includes(id)) {
            return false
          }
        } else if (action === 'scheme') {
          if (!Object.hasOwn(data.plans || {}, id)) return false
        } else if (action === 'threshold') {
          if (data.threshold == null || !/^(100|[1-9]?\d)$/.test(id)) return false
        } else {
          return false
        }
        req.scheme = data.schemeId
      } else if (mode === 'volume') {
        if (action === 'mute-input') {
          if (!inputPage || typeof value !== 'boolean' || !state.volume?.inputs?.some(i => i.id === id && i.active)) return false
          req.value = value
          if (value) stopPeak()
        } else if (action === 'app-mute' || action === 'app-volume') {
          if (!mixerPage || !state.volume?.sessions?.some(s => s.id === id)) return false
          if (action === 'app-mute' ? typeof value !== 'boolean' : !Number.isFinite(value)) return false
          req.value = action === 'app-mute' ? value : Math.max(0, Math.min(100, Math.round(value)))
        } else {
          if (action !== 'select' && action !== 'select-input') return false
          const items = action === 'select-input' ? state.volume?.inputs : state.volume?.items
          if (!items?.some(item => item.id === id)) return false
        }
      } else {
        const target = state.brightness?.items?.find(item => item.id === id)
        if (action !== 'set' || !target?.writable || !Number.isFinite(value)) return false
        req.value = Math.max(0, Math.min(100, Math.round(value)))
        if (target.primary) queue.delete('adjust')
      }
      req.id = id
    }
    // A page switch may arrive during the previous audio query. Keep one fresh read queued.
    if (action === 'list' && working.has(mode) && mode !== 'volume') return true
    queue.set(action === 'list' || mode === 'battery' ? action : action + ':' + id, req)
    drain(mode)
    return true
  }

  function primary() {
    const items = state.brightness?.items || []
    return items.find(item => item.primary) || items[0]
  }

  function open(mode, page) {
    visible = mode
    inputPage = mode === 'volume' && page === 'input'
    mixerPage = mode === 'volume' && page === 'mixer'
    if (!mixerPage && state.volume) {
      delete state.volume.sessions
      delete state.volume.mixerError
    }
    if (!inputPage) stopPeak()
    if (mode === 'controls') run({ mode: 'brightness' })
    else if (Object.hasOwn(programs, mode)) run({ mode })
    if (mode) startPolling()
    else stopPolling()
  }

  return {
    run,
    watchInput,
    primary,
    state,
    open,
    start() {
      if (closed || backgroundRead) return
      run({ mode: 'brightness' })
      // The helper can exit between reads. Open panels already poll more frequently.
      backgroundRead = setInterval(() => {
        if (visible !== 'brightness' && visible !== 'controls' && watchBrightness()) {
          run({ mode: 'brightness' })
        }
      }, BACKGROUND_READ_MS)
      backgroundRead.unref?.()
    },
    stop() {
      closed = true
      clearTimeout(peakLease)
      clearInterval(peakTimer)
      peakLease = null
      clearInterval(backgroundRead)
      stopPolling()
      for (const helper of Object.values(helpers)) helper.stop()
    },
  }
}

module.exports = { create, shouldWatchBrightness }
