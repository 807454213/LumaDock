const path = require('node:path')
const { channel } = require('./devices.cjs')

function create({ notify, readonly = false, factory = channel }) {
  let helper = null, pendingCover = null
  let state = {}
  let details = false
  let timer, reading, writing = false
  let watching = false, pending = false

  function schedule() {
    clearInterval(timer)
    if (!helper) return
    // NetEase's accessible seek bar does not send Windows timeline events.
    timer = setInterval(refresh, watching && !details ? 30000 : 2000)
    timer.unref()
  }

  function onEvent(type) {
    if (type === 'media') return refresh()
    if (type !== 'watching' && type !== 'unavailable') return
    watching = type === 'watching'
    schedule()
  }

  function publish(next) {
    if (JSON.stringify(next) === JSON.stringify(state)) return
    state = next
    notify()
  }

  async function refresh() {
    const current = helper
    if (!current || writing) return
    if (reading) {
      pending = true
      return
    }
    reading = current
    pending = false
    const detailRead = details
    const result = await current.ask(detailRead ? 'details' : 'status', 8000)
    if (helper !== current) return
    reading = null
    if (writing) return // control() always refreshes after a write.
    if (details !== detailRead) return refresh()
    publish(result || { error: true })
    if (pending) return refresh()
  }

  function showDetails(on) {
    if (details === on) return
    details = on
    schedule()
    refresh()
  }

  function enable(on) {
    if (on === !!helper) return
    if (!on) {
      const old = helper
      pendingCover = null
      helper = reading = null
      writing = pending = watching = false
      clearInterval(timer)
      old.stop()
      state = {}
      return
    }
    helper = factory(path.join(__dirname, 'native', 'Media.exe'), ['--watch'], {
      onEvent,
      onClose: () => onEvent('unavailable'),
    })
    schedule()
    refresh()
  }

  function trackCommand(action, track) {
    if (!track?.source || state.source !== track.source) return null
    const command = { action, source: track.source }
    for (const field of ['title', 'artist', 'album']) {
      command[field] = state[field] || ''
      if (command[field] !== (track[field] || '')) return null
    }
    return command
  }

  async function cover(track) {
    const command = trackCommand('cover', track)
    if (!helper || !command) return null
    const current = helper
    const key = JSON.stringify(command)
    // The island and the details view can ask for the same track together.
    // Coalesce only in flight. Never cache a full-size cover after delivery.
    if (pendingCover?.key === key) return pendingCover.promise
    const token = { key }
    pendingCover = token
    token.promise = Promise.resolve(current.ask(key, 12000)).then(result => {
      if (helper !== current || !trackCommand('cover', command)) return null
      return result?.cover || null
    }).finally(() => { if (pendingCover === token) pendingCover = null })
    return token.promise
  }

  async function control(action, source, track) {
    const current = helper
    if (readonly || !current || writing || !['previous', 'play', 'pause', 'next', 'seek'].includes(action) ||
        !source || state.source !== source || !state[action]) return false
    let command = { action, source }
    if (action === 'seek') {
      command = trackCommand(action, track)
      if (!command || !Number.isFinite(track.seconds) || track.seconds < state.seekMin || track.seconds > state.seekMax) return false
      if (state.cloudProgress) {
        if (!details || !track.cloudProgress || track.percent !== state.percent) return false
        command.fraction = String(track.seconds / state.seekMax)
      } else if (track.cloudProgress) return false
      command.seconds = String(track.seconds)
    }
    writing = true
    notify()
    try {
      const result = await current.ask(JSON.stringify(command), 8000)
      return result?.ok === true
    } finally {
      if (helper === current) {
        writing = false
        notify()
        await refresh()
      }
    }
  }

  return { enable, showDetails, refresh, control, cover, get state() { return { ...state, busy: writing } } }
}

module.exports = { create }
