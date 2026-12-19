import { useEffect, useRef, useState } from 'react'

function destination(element) {
  if (element.closest('.status-clock')) return 'island'
  const id = element.closest('[data-action]')?.dataset.action
  return id === 'folders' || id === 'shelf' ? id : 'bar'
}

// The island handles its own drop. Watch it in capture so the two other
// targets still light up, without opening the shelf or adding anything twice.
export default function useBarFileDrop({ call, hidden, quickOpen, quickMode }) {
  const [target, setTarget] = useState(null)
  const [compact, setCompact] = useState(false)
  const [exporting, setExporting] = useState(false)
  const [result, setResult] = useState(null)
  const current = useRef(null)
  const light = useRef(null)
  const dismiss = useRef()
  const shelf = !hidden.includes('shelf')
  useEffect(() => {
    const stop = window.dock.onShelfDrag(active => {
      setExporting(active)
      if (!active) reset()
    })
    return () => {
      stop()
      clearTimeout(dismiss.current)
    }
  }, [])

  function over(e) {
    if (!e.dataTransfer.types.includes('Files')) return
    const to = destination(e.target)
    if (to === 'folders' || shelf) {
      e.preventDefault()
      e.dataTransfer.dropEffect = 'copy'
    }
    // Target boxes stay fixed while dragging. Read the box once on entry,
    // before writing CSS, and skip repeated OLE events at the same point.
    if (to === 'folders' || to === 'shelf') {
      const button = e.target.closest('[data-action]')
      if (light.current?.button !== button) {
        light.current = { button, box: button.getBoundingClientRect() }
      }
      const { box, ratio } = light.current
      const next = Math.max(0, Math.min(100, Math.round(100 * (e.clientX - box.left) / (box.width || 1))))
      if (ratio !== next) {
        light.current.ratio = next
        button.style.setProperty('--drop-light', next + '%')
      }
    } else light.current = null
    if (to === current.current) return
    // A wider island cue or a new foreground title can otherwise shift the
    // buttons out from under a stationary cursor on a crowded bar.
    if (!current.current) {
      const bar = e.currentTarget
      const label = bar.querySelector('[data-action=active]')
      const clock = bar.querySelector('.status-clock')
      if (label) bar.style.setProperty('--drag-active', label.offsetWidth + 'px')
      if (clock) {
        const width = clock.offsetWidth
        bar.style.setProperty('--drag-calendar', width + 'px')
        setCompact(width < 136)
      }
    }
    current.current = to
    setTarget(to)
    setResult(null)
    // Send transitions only. The main process owns the dwell timer across
    // both windows, including when Chromium throttles the transparent bar.
    if (to === 'folders') {
      const r = light.current.box
      call('file-hover', { mode: to, x: r.left + r.width / 2 })
    } else if (to !== 'island' && !exporting && shelf &&
        !(to === 'bar' && quickOpen && quickMode === 'folders')) {
      call('file-hover', { mode: 'shelf', x: e.clientX })
    } else call('file-hover', null)
  }

  function reset() {
    if (current.current) call('file-hover', null)
    current.current = null
    light.current = null
    setTarget(null)
  }

  async function drop(e) {
    e.preventDefault()
    const files = Array.from(e.dataTransfer.files)
    if (!files.length) return
    if (destination(e.target) !== 'folders') {
      if (shelf) window.dock.storeFiles(files)
      return
    }
    let text
    try {
      const reply = await window.dock.storeFolders(files)
      if (!reply) return
      text = reply.message
    } catch { text = '添加失败，请重试。' }
    clearTimeout(dismiss.current)
    setResult({ kind: 'folders', text })
    dismiss.current = setTimeout(() => setResult(null), 2100)
  }

  const notice = target === 'folders' ? { kind: 'folders', text: compact ? '收藏' : '松手收藏文件夹' }
    : target === 'shelf' ? { kind: 'shelf', text: compact ? '暂存' : '松手暂存' } : result
  return {
    notice,
    drag: target || (exporting ? 'source' : undefined),
    bindings: {
      onDragEnterCapture: over,
      onDragOverCapture: over,
      onDragLeave: e => { if (!e.currentTarget.contains(e.relatedTarget)) reset() },
      onDropCapture: reset,
      onDrop: drop,
    },
  }
}
