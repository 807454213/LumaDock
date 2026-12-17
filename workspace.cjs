const { spawn } = require('node:child_process')
const { createInterface } = require('node:readline')
const path = require('node:path')

module.exports = function workspace(screen, update, log) {
  let child = null
  let key = ''
  let stopped = false
  let retry = null
  let desired = null

  function apply() {
    if (stopped || !desired) return
    if (!child) {
      const proc = (child = spawn(path.join(__dirname, 'native', 'BarSpace.exe'), [], {
        windowsHide: true,
        stdio: ['pipe', 'pipe', 'ignore'],
      }))
      const lost = () => {
        if (proc !== child) return
        child = null
        key = ''
        update(null)
        if (!stopped && desired) {
          clearTimeout(retry)
          retry = setTimeout(apply, 2500)
        }
      }
      proc.on('error', err => {
        log(err)
        lost()
      })
      proc.stdin.on('error', () => {
        try { proc.kill() } catch {}
        lost()
      })
      proc.once('exit', lost)
      createInterface({ input: proc.stdout }).on('line', line => {
        if (stopped || proc !== child || !desired || line === 'off') return
        if (line === 'failed') {
          key = ''
          update(null)
          clearTimeout(retry)
          retry = setTimeout(apply, 2500)
          return
        }
        const [x, y, width, height] = line.split(' ').map(Number)
        if (![x, y, width, height].every(Number.isFinite) || width < 1 || height < 1) return
        const rect = screen.screenToDipRect(null, { x, y, width, height })
        if (screen.getDisplayMatching(rect).id === desired.id) update(rect)
      })
    }
    const bounds = desired.bounds
    const mid = screen.dipToScreenPoint({
      x: bounds.x + Math.floor(bounds.width / 2),
      y: bounds.y + Math.floor(bounds.height / 2),
    })
    const next = [mid.x, mid.y, Math.round(39 * desired.scaleFactor)].join(' ')
    if (next !== key) {
      key = next
      child.stdin.write(key + '\n')
    }
  }

  return {
    sync(display) {
      desired = display
      if (display) apply()
      else if (child) {
        const proc = child
        child = null
        key = ''
        clearTimeout(retry)
        proc.stdin.end('quit\n')
        update(null)
      }
    },
    stop() {
      stopped = true
      clearTimeout(retry)
      if (child) child.stdin.end('quit\n')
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
