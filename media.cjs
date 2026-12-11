const path = require('node:path')
const { channel } = require('./devices.cjs')

function create({ notify, readonly = false, factory = channel }) {
  let helper = null
  let state = {}
  let timer, reading, writing = false

  function publish(next) {
    if (JSON.stringify(next) === JSON.stringify(state)) return
    state = next
    notify()
  }

  async function refresh() {
    const current = helper
    if (!current || reading || writing) return
    reading = current
    const result = await current.ask('status', 8000)
    if (reading === current) reading = null
    if (helper === current && !writing) publish(result || { error: true })
  }

  function enable(on) {
    if (on === !!helper) return
    if (!on) {
      const old = helper
      helper = reading = null
      writing = false
      clearInterval(timer)
      old.stop()
      state = {}
      return
    }
    helper = factory(path.join(__dirname, 'native', 'Media.exe'))
    refresh()
    timer = setInterval(refresh, 2000)
    timer.unref()
  }

  async function control(action, source) {
    const current = helper
    if (readonly || !current || writing || !['previous', 'play', 'pause', 'next'].includes(action) ||
        !source || state.source !== source || !state[action]) return false
    writing = true
    notify()
    try {
      const result = await current.ask(JSON.stringify({ action, source }), 8000)
      return result?.ok === true
    } finally {
      if (helper === current) {
        writing = false
        notify()
        refresh()
      }
    }
  }

  return { enable, control, get state() { return { ...state, busy: writing } } }
}

module.exports = { create }
