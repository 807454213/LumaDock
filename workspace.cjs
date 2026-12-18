module.exports = function workspace(screen, update, log, host = require('./host.cjs')) {
  let key = ''
  let token = 0
  let desired = null
  let retry = null
  let stopped = false

  function lost(id) {
    if (stopped || id !== token || !desired || retry) return
    retry = setTimeout(() => {
      retry = null
      key = ''
      sync(desired)
    }, 2500)
    retry.unref?.()
    update(null)
  }

  const unsubscribe = host.onBar(data => {
    if (!desired || stopped) return
    if (!data) return lost(token)
    if (data.token !== token) return // A callback from the previous monitor.
    const { x, y, width, height } = data
    if (data.failed || ![x, y, width, height].every(Number.isFinite) || width < 1 || height < 1) {
      return lost(token)
    }
    const rect = screen.screenToDipRect(null, { x, y, width, height })
    if (screen.getDisplayMatching(rect).id !== desired.id) return lost(token)
    clearTimeout(retry)
    retry = null
    update(rect)
  })

  function sync(display) {
    if (stopped) return
    desired = display
    if (!display) {
      if (!key) return
      ++token
      key = ''
      clearTimeout(retry)
      retry = null
      host.request('bar off').catch(log)
      update(null)
      return
    }
    const { bounds, scaleFactor } = display
    const mid = screen.dipToScreenPoint({
      x: bounds.x + Math.floor(bounds.width / 2),
      y: bounds.y + Math.floor(bounds.height / 2),
    })
    const args = [mid.x, mid.y, Math.round(39 * scaleFactor)].join(' ')
    const next = display.id + ' ' + args
    if (next === key) return
    key = next
    clearTimeout(retry)
    retry = null
    const id = ++token
    host.request('bar ' + id + ' ' + args).then(ok => {
      if (!ok) lost(id)
    }).catch(err => { log(err); lost(id) })
  }

  return {
    sync,
    stop() {
      if (stopped) return
      stopped = true
      clearTimeout(retry)
      unsubscribe()
      if (key) host.request('bar off').catch(log)
    },
  }
}

module.exports.intersects = function intersects(frame, bar) {
  return (
    !!frame &&
    frame.right > bar.x &&
    frame.left < bar.x + bar.width &&
    frame.bottom > bar.y &&
    frame.top < bar.y + bar.height - 1
  )
}
