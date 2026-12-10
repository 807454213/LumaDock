const path = require('node:path')
const { channel } = require('./devices.cjs')

function create({ readonly = false, notify, factory = channel }) {
  const state = { enabled: null, available: false, busy: false, clients: 0, error: null }
  let helper, timer, reading, writing = false, visible = false, stopped = false

  async function request(command) {
    helper ??= factory(path.join(__dirname, 'native', 'Hotspot.exe'), [], { idleMs: 15000 })
    try {
      return await helper.ask(command, command === 'status' ? 7000 : 30000)
    } catch {
      return null
    }
  }

  function publish(result, expected) {
    if (stopped) return
    state.enabled = typeof result?.enabled === 'boolean' ? result.enabled : null
    state.busy = result?.busy === true
    state.available = result?.available === true && (state.enabled !== null || state.busy)
    state.clients = state.enabled && Number.isInteger(result.clients) ? Math.max(0, result.clients) : 0
    state.error = result?.error || null
    if (!state.error && !state.available) state.error = '热点暂不可用'
    if (!state.error && !state.busy && expected !== undefined && expected !== state.enabled) {
      state.error = 'Windows 未确认热点切换'
    }
    notify()
  }

  function refresh() {
    if (!visible || stopped || writing || reading) return
    reading = request('status').then(result => {
      reading = null
      if (!writing) publish(result)
    })
  }

  return {
    state,
    open(show) {
      if (stopped || visible === show) return
      visible = show
      clearInterval(timer)
      if (!visible) return
      if (!writing) {
        state.busy = true
        state.error = null
      }
      refresh()
      timer = setInterval(refresh, 5000)
      timer.unref?.()
    },
    async set(value) {
      if (readonly || stopped || !visible || writing || state.busy || !state.available ||
          typeof value !== 'boolean' || value === state.enabled) return false
      writing = state.busy = true
      state.error = null
      notify()
      // Do not let an older periodic status result overwrite the user action.
      if (reading) await reading
      if (stopped) return false
      const result = await request(value ? 'on' : 'off')
      writing = false
      publish(result, value)
      return !stopped && state.enabled === value && !state.error
    },
    stop() {
      stopped = true
      clearInterval(timer)
      helper?.stop()
    },
  }
}

module.exports = { create }
