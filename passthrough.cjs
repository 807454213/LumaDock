// Keep hit testing exact. A wider approach zone only changes the sampling
// rate, never which part of a transparent Dock captures the pointer.
function dockHit(g, pos, position, hidden, hover) {
  const x = pos.x - g.x
  const y = pos.y - g.y
  const distance = g.side ? (position === 'left' ? x : g.w - x) : g.h - y
  const offset = Math.abs(g.side ? y - g.h / 2 : x - g.w / 2)
  const inside = offset <= g.span / 2 + 2 && distance >= 0 &&
    distance <= (hover ? g.depth : hidden ? 3 : g.thick + 8)
  const near = offset <= (g.side ? g.h : g.w) / 2 + 64 &&
    distance >= -64 && distance <= g.depth + 64
  return { inside, near }
}

function barReveal(a, pos, overlap, revealAt, now) {
  if (!overlap || pos.x < a.x || pos.x >= a.x + a.width ||
      pos.y < a.y || pos.y >= a.y + a.height) return 0
  return revealAt || (pos.y < a.y + 2 ? now + 400 : 0)
}

const FAST = 50
const IDLE = 250

function watchPointer(sample) {
  let delay = FAST
  let timer = setInterval(tick, delay)
  function tick() {
    const state = sample()
    if (!state || !timer) return
    const { near, autoHide, hidden, hover, menuOpen, overlap, full } = state
    const next = near || autoHide || hidden || hover || menuOpen || overlap || full ? FAST : IDLE
    if (delay === next) return
    clearInterval(timer)
    delay = next
    timer = setInterval(tick, delay)
  }
  return {
    // Forwarded mouse moves and state changes interrupt an idle interval.
    // While fast, never let a stream of events postpone the next tick.
    wake() { if (timer && delay === IDLE) tick() },
    stop() { clearInterval(timer); timer = null },
  }
}

module.exports = { dockHit, barReveal, watchPointer }
