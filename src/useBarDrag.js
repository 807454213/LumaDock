import { useRef, useState } from 'react'
import { moveBarItem } from './bar-layout.mjs'

function dropPosition(bar, drag, x, y, centered) {
  const bounds = bar.getBoundingClientRect()
  if (x < bounds.left || x > bounds.right || y < bounds.top || y > bounds.bottom) return null
  if (centered) {
    // Use the untransformed clock bounds even when dragging the clock itself.
    const clock = drag.centerClockRect
    if (clock && x >= clock.left && x <= clock.right) return null
  }
  const left = bar.querySelector('nav[data-side=left]')
  const right = bar.querySelector('nav[data-side=right]')
  const split = (left.getBoundingClientRect().right + right.getBoundingClientRect().left) / 2
  const group = x < split ? left : right
  const items = [...group.querySelectorAll('[data-action]')].filter(el =>
    el.dataset.action !== drag.id && el.getBoundingClientRect().width > 0)
  const before = items.find(el => {
    const r = el.getBoundingClientRect()
    return x < r.left + r.width / 2
  })
  const side = group.dataset.side
  const edge = before?.getBoundingClientRect().left ?? items.at(-1)?.getBoundingClientRect().right ??
    (side === 'left' ? bounds.left + 12 : bounds.right - 12)
  return { side, before: before?.dataset.action, marker: edge - bounds.left }
}

export default function useBarDrag(layout, centered, save) {
  const gesture = useRef(null)
  const suppressClick = useRef(false)
  const [preview, setPreview] = useState(null)

  function finish() {
    gesture.current = null
    setPreview(null)
  }

  function onPointerDown(e) {
    if (!e.isPrimary || e.button !== 0) return
    suppressClick.current = false
    const item = e.target.closest('[data-action]')
    if (!item) return
    const group = item.closest('nav')
    const clock = e.currentTarget.querySelector(':scope > [data-action=calendar]')
    gesture.current = {
      pointer: e.pointerId, id: item.dataset.action, x: e.clientX, y: e.clientY,
      scale: group?.offsetWidth ? group.getBoundingClientRect().width / group.offsetWidth : 1,
      centerClockRect: clock?.getBoundingClientRect(), moving: false,
    }
  }

  function onPointerMove(e) {
    const drag = gesture.current
    if (!drag || drag.pointer !== e.pointerId) return
    if ((e.buttons & 1) === 0) { finish(); return }
    const dx = e.clientX - drag.x
    if (!drag.moving && Math.hypot(dx, e.clientY - drag.y) < 5) return
    if (!drag.moving) e.currentTarget.setPointerCapture(e.pointerId)
    drag.moving = true
    suppressClick.current = true
    const target = dropPosition(e.currentTarget, drag, e.clientX, e.clientY, centered)
    setPreview({ id:drag.id, dx:dx / (drag.scale || 1), marker:target?.marker })
  }

  function onPointerUp(e) {
    const drag = gesture.current
    if (!drag || drag.pointer !== e.pointerId) return
    finish()
    if (!drag.moving) return
    const target = dropPosition(e.currentTarget, drag, e.clientX, e.clientY, centered)
    if (!target) return
    const remaining = layout[target.side].filter(key => key !== drag.id)
    const index = target.before ? remaining.indexOf(target.before) : remaining.length
    const next = moveBarItem(layout, drag.id, target.side, index)
    const uncenter = centered && drag.id === 'calendar'
    if (uncenter || next[target.side].some((key,i) => key !== layout[target.side][i])) {
      save(uncenter ? { barLayout:next, centerClock:false } : { barLayout:next })
    }
  }

  function cancel(e) {
    if (e.pointerId === gesture.current?.pointer) finish()
  }
  function onClickCapture(e) {
    if (suppressClick.current && e.detail > 0) {
      e.preventDefault()
      e.stopPropagation()
      suppressClick.current = false
    }
  }

  return {
    preview,
    handlers: { onPointerDown, onPointerMove, onPointerUp, onPointerCancel:cancel, onLostPointerCapture:cancel, onClickCapture },
  }
}
