const path = require('node:path')
const { channel } = require('./devices.cjs')

// Keep just one trailing read while a slow query (or icon lookup) is in flight.
function coalesce(read) {
  let running = false, pending = false
  return async () => {
    pending = true
    if (running) return
    running = true
    try {
      do {
        pending = false
        await read()
      } while (pending)
    } finally {
      running = false
    }
  }
}

function create(factory = channel) {
  let watching = false, recovering = false, observer
  const helper = factory(path.join(__dirname, 'native', 'WindowHost.exe'), ['--watch'], {
    onEvent(type) {
      if (type === 'watching' || type === 'unavailable') {
        watching = type === 'watching'
        observer?.schedule()
        if (recovering) observer?.refresh()
        recovering = false
      } else if (type === 'windows') observer?.refresh()
      else if (type === 'frame') observer?.frame()
    },
    onClose() {
      // Polling restarts the helper after the channel's retry delay.
      watching = false
      recovering = true
      observer?.schedule()
    },
  })

  function watch({ readFrame, readList }) {
    observer?.stop()
    let frameTimer, listTimer
    const frame = coalesce(readFrame)
    const list = coalesce(readList)
    function refresh() {
      frame()
      list()
    }
    function clear() {
      clearInterval(frameTimer)
      clearInterval(listTimer)
    }
    function schedule() {
      clear()
      // Default to the original cadence until the helper confirms every hook.
      if (!watching) {
        frameTimer = setInterval(frame, 160)
        frameTimer.unref()
      }
      listTimer = setInterval(watching ? refresh : list, watching ? 15000 : 1100)
      listTimer.unref()
    }
    function stop() {
      clear()
      observer = null
    }
    observer = { refresh, frame, schedule, stop }
    schedule()
    refresh()
    return observer
  }

  return { request: command => helper.ask(command, 3000), stop: helper.stop, watch }
}

module.exports = { ...create(), create }
