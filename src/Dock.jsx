import { playIconClick } from './icon-click'
import React, { useState, useEffect, useRef } from 'react'
import { Settings2, Trash2, ChevronLeft, ChevronRight } from 'lucide-react'
import { GlassCard } from '@/components/liquid-glass/glass-card'
import DockIcon from './icons/DockIcon'

const { call, drop } = window.dock
const themes = {
  ocean: 'bg-[#243e5b]',
  pearl: 'bg-[#edf5ff]',
  ink: 'bg-[#181921]',
}

function Calendar() {
  const [now, setNow] = useState(new Date())
  useEffect(() => {
    const timer = setInterval(() => setNow(new Date()), 30000)
    return () => clearInterval(timer)
  }, [])
  return (
    <div className="day">
      <b>星期{'日一二三四五六'[now.getDay()]}</b>
      <span>{now.getDate()}</span>
    </div>
  )
}

export default function Dock({ items, prefs: p, hidden, geo: g, nativePlate }) {
  const [over, setOver] = useState(-1)
  const [shown, setShown] = useState(false)
  const [page, setPage] = useState(0)
  const [jump, setJump] = useState('')
  const [missing, setMissing] = useState(false)
  const area = useRef()
  const timer = useRef()
  const drag = useRef()
  const [dropKey, setDropKey] = useState('')
  function canGroup(e, it) {
    if (!drag.current || drag.current.members || !it.pinned || drag.current.path === it.path) return false
    const rect = e.currentTarget.getBoundingClientRect()
    const ratio = g.side ? (e.clientY - rect.top) / rect.height : (e.clientX - rect.left) / rect.width
    return ratio > 0.22 && ratio < 0.78
  }
  const delay = useRef()

  const entries = [
    ...items,
    ...(p.calendar ? [{ name: '日历', key: 'calendar' }] : []),
    { name: 'Luma 设置', key: 'settings' },
    { name: '回收站', key: 'trash' },
  ]
  const current = entries[over]
  const win = current?.wins?.[page]
  const hasPreview = shown && p.preview && !!win
  const axis = 19 + (over + 0.5) * g.step
  const offset = Math.min(g.side ? 115 : 130, Math.max(0, (g.span - 16) / 2))
  const anchor = Math.max(offset, Math.min(g.span - offset, axis))

  function leave() {
    clearTimeout(delay.current)
    delay.current = setTimeout(() => {
      setOver(-1)
      call('hover', false)
    }, 110)
  }

  function enter(index) {
    clearTimeout(delay.current)
    call('hover', true)
    if (index !== over) {
      setShown(false)
      setOver(index)
      setPage(0)
    }
  }

  useEffect(() => {
    if (hidden) {
      setOver(-1)
      call('hover', false)
    }
    if (over < 0 || hidden) return
    const handle = setTimeout(() => setShown(true), 460)
    return () => clearTimeout(handle)
  }, [over, hidden])

  useEffect(() => {
    if (!hasPreview) return
    let cancelled = false
    setMissing(false)
    const handle = setTimeout(() => {
      if (!area.current) return
      const { x, y, width, height } = area.current.getBoundingClientRect()
      call('preview', { hwnd: win.hwnd, rect: [x, y, width, height] }).then(ok => {
        if (!cancelled) setMissing(!ok)
      })
    }, 50)
    return () => {
      cancelled = true
      clearTimeout(handle)
      call('unpreview')
    }
  }, [hasPreview, win?.hwnd, g.x, g.y, g.w, g.h, anchor, p.position, g.thick])

  function click(it) {
    setShown(false)
    call('unpreview')
    if (p.bounce && !it.wins?.length) {
      clearTimeout(timer.current)
      setJump(it.path || it.key)
      timer.current = setTimeout(() => setJump(''), 510)
    }
    if (it.key) call('system', it.key)
    else call('open', it.path)
  }

  const tipPosition = g.side
    ? { top: anchor, [p.position]: g.thick + (hasPreview ? 12 : g.size * (p.zoom - 1) + 14) }
    : { left: anchor, bottom: g.thick + (hasPreview ? 12 : g.size * (p.zoom - 1) + 14) }

  return (
    <main
      data-click-motion={p.clickMotion}
      className={'shelf ' + p.position + ' ' + p.theme + (hidden && !nativePlate ? ' hidden-dock' : '')}
      style={{
        '--size': g.size + 'px',
        '--step': g.step + 'px',
        '--thick': g.thick + 'px',
        '--span': g.span + 'px',
      }}
      onMouseLeave={leave}
      onMouseEnter={() => clearTimeout(delay.current)}
      onContextMenu={e => {
        e.preventDefault()
        call('menu')
      }}
      onDragOver={e => e.preventDefault()}
      onDrop={e => {
        e.preventDefault()
        if (e.dataTransfer.files.length) drop(Array.from(e.dataTransfer.files))
      }}
    >
      {p.dockOpacity > 0 && !nativePlate && (
        <GlassCard
          material="tinted"
          style={{ opacity: p.dockOpacity / 100 }}
          className={'surface rounded-[26px] ' + themes[p.theme]}
        >
          <div className="reflection" />
        </GlassCard>
      )}
      <div className="row">
        {entries.map((it, i) => {
          const key = it.path || it.key
          const distance = Math.abs(i - over)
          const factor =
            over < 0 || !p.motion || hasPreview ? 0 : distance === 0 ? 1 : distance === 1 ? 0.36 : 0
          const scale = 1 + (p.zoom - 1) * factor
          const shift =
            over < 0 || !p.motion || hasPreview
              ? 0
              : Math.sign(i - over) *
                Math.min(1, distance === 1 ? 0.57 : 0.73) *
                g.size *
                (p.zoom - 1)
          const lift = (scale - 1) * g.size * 0.5
          const x = g.side ? (p.position === 'left' ? lift : -lift) : shift
          const y = g.side ? shift : -lift
          return (
            <button
              key={key}
              aria-label={it.name}
              data-drop={dropKey === key || undefined}
              className={'slot ' + (it.pinned ? 'fixed-item ' : '') + (i === items.length ? 'split' : '')}
              onMouseEnter={() => enter(i)}
              onClick={event => {
                playIconClick(event.currentTarget, p.clickMotion)
                click(it)
              }}
              onContextMenu={e => {
                e.preventDefault()
                e.stopPropagation()
                if (it.key === 'trash') call('trash', 'open')
                else call('menu', it.path)
              }}
              draggable={!!it.pinned}
              onDragStart={e => {
                drag.current = it
                setOver(-1)
                e.dataTransfer.setData('text/plain', it.name)
                e.dataTransfer.effectAllowed = 'move'
                setShown(false)
              }}
              onDragEnd={() => {
                drag.current = null
                setDropKey('')
                leave()
              }}
              onDragOver={e => {
                e.preventDefault()
                const trash = it.key === 'trash' && e.dataTransfer.types.includes('Files')
                setDropKey(trash || canGroup(e, it) ? key : '')
              }}
              onDragLeave={() => setDropKey('')}
              onDrop={e => {
                setDropKey('')
                if (it.key === 'trash') {
                  e.preventDefault()
                  e.stopPropagation()
                  if (!drag.current && e.dataTransfer.files.length) window.dock.recycle(Array.from(e.dataTransfer.files))
                } else if (drag.current && it.pinned) {
                  e.preventDefault()
                  e.stopPropagation()
                  call(canGroup(e, it) ? 'combine' : 'move', [drag.current.path, it.path])
                  drag.current = null
                }
              }}
            >
              <div className="glyph" style={{ transform: `translate(${x}px,${y}px) scale(${scale})` }}>
                <span className="click-ring" aria-hidden="true" />
                <div className={jump === key ? 'art jumping' : 'art'}>
                  {it.members ? (
                    <span className="dock-stack">
                      {it.members.slice(0, 4).map(member => (
                        <span key={member.path}><DockIcon item={member} pack={p.dockPack} /></span>
                      ))}
                    </span>
                  ) : it.key === 'trash' ? (
                    <span className="dock-trash"><Trash2 size="67%" strokeWidth={1.7}/></span>
                  ) : <DockIcon item={it} pack={p.dockPack}>
                    {it.key === 'calendar' ? (
                      <Calendar />
                    ) : it.key === 'settings' ? (
                      <div className="controls">
                        <Settings2 size="69%" />
                      </div>
                    ) : null}
                  </DockIcon>}
                </div>
              </div>
              {!!it.wins?.length && <i className="marker" />}
            </button>
          )
        })}
      </div>
      {current && !hidden && (
        <aside
          className={'hint ' + (hasPreview ? 'preview' : '')}
          style={tipPosition}
          onMouseEnter={() => clearTimeout(delay.current)}
          onMouseLeave={leave}
        >
          {hasPreview && (
            <button ref={area} className="shot" onClick={() => call('toggle', win.hwnd)}>
              {missing && '点击切换窗口'}
            </button>
          )}
          <div className="caption">
            {hasPreview && current.wins.length > 1 && (
              <button onClick={() => setPage((page + current.wins.length - 1) % current.wins.length)}>
                <ChevronLeft size={16} />
              </button>
            )}
            <span>{hasPreview ? win.title : current.name}</span>
            {hasPreview && current.wins.length > 1 && (
              <button onClick={() => setPage((page + 1) % current.wins.length)}>
                <ChevronRight size={16} />
              </button>
            )}
          </div>
        </aside>
      )}
    </main>
  )
}
