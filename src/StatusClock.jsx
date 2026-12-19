import { useEffect, useLayoutEffect, useRef, useState } from 'react'
import { ArrowDown, BatteryCharging, Download, FolderPlus, Layers, Plus, Sun, Timer, Volume2, VolumeX } from 'lucide-react'
import { Song, useIslandArt } from './IslandMusic'
import { Transport, useFailure } from './MediaControls'
import { clockChange, clockContent, liveActivities, panelFor } from './clock-status.mjs'
import { formatClock } from './clock.mjs'
import { GlassCard } from '@/components/liquid-glass/glass-card'
import './island-themes.css'
import './status-clock.css'

const glassLight = { light: 1, rim: 1.25, rimWidth: .7, bevel: .84, reflection: 1.6, inner: .46, fresnel: 1.4 }

const icons = { volume: Volume2, mute: VolumeX, brightness: Sun, shelf: Layers, folders: FolderPlus,
  battery: BatteryCharging, power: Timer, update: Download, drop: Plus }
const reducedMotion = window.matchMedia('(prefers-reduced-motion: reduce)')

function useClockNotice({ volume, muted, brightness }, charging, shelfCount) {
  const [notice, show] = useState(null)
  const last = useRef(null)
  const timeout = useRef()
  useEffect(() => {
    const next = { volume, muted, brightness, charging, shelfCount }
    const change = clockChange(last.current, next)
    last.current = next
    if (!change) return
    clearTimeout(timeout.current)
    show(change)
    timeout.current = setTimeout(() => show(null), 2000)
  }, [volume, muted, brightness, charging, shelfCount])
  useEffect(() => () => clearTimeout(timeout.current), [])
  return notice
}

// Only the background changes width. The final hit targets and the two
// toolbar groups are laid out once, and both end caps stay circular.
function useCapsule(motion) {
  const ref = useRef(null)
  useLayoutEffect(() => {
    const shell = ref.current
    const lens = shell.querySelector('.clock-lens')
    let width = shell.offsetWidth
    let animation, reveal
    const observer = new ResizeObserver(() => {
      const next = shell.offsetWidth
      if (next === width) return
      const start = animation?.playState === 'running' ? lens.offsetWidth : width
      width = next
      animation?.cancel()
      reveal?.cancel()
      if (motion && !reducedMotion.matches && start && next) {
        const timing = { duration: 250, easing: 'cubic-bezier(.2,.86,.28,1)' }
        animation = lens.animate([{ width: start + 'px' }, { width: next + 'px' }], timing)
        // Keep the time and icons within the black surface as it expands.
        if (next > start) reveal = shell.animate([
          { clipPath: 'inset(-10px ' + ((next - start) / 2 - 2) + 'px round 23px)' },
          { clipPath: 'inset(-10px -10px round 23px)' },
        ], timing)
      }
    })
    observer.observe(shell)
    return () => { observer.disconnect(); animation?.cancel(); reveal?.cancel() }
  }, [motion])
  return ref
}

function Dial({ now, seconds }) {
  const minute = now.getMinutes()
  const hour = (now.getHours() % 12) * 30 + minute / 2
  return <svg className="clock-dial" viewBox="0 0 20 20" width="20" height="20" aria-hidden="true">
    <circle cx="10" cy="10" r="9.5" fill="var(--dial-face, #f5f6fa)"/>
    <path d="M10 2v1 M18 10h-1 M10 18v-1 M2 10h1" stroke="var(--dial-tick, #646772)" strokeWidth="1.1" strokeLinecap="round"/>
    <g stroke="var(--dial-hand, #16171b)" strokeLinecap="round">
      <path d="M10 10V6" strokeWidth="1.9" transform={`rotate(${hour} 10 10)`}/>
      <path d="M10 10V3.7" strokeWidth="1.45" transform={`rotate(${minute * 6} 10 10)`}/>
    </g>
    {seconds && <path d="M10 12V2" stroke="#f76434" strokeWidth="1.15" strokeLinecap="round"
      transform={`rotate(${now.getSeconds() * 6} 10 10)`}/>}
    <circle cx="10" cy="10" r="1.35" fill="#ff6035"/>
  </svg>
}

function Time({ value }) {
  const [main, seconds] = value.split(/(?<=:\d\d)(?=:\d\d$)/)
  return <time>{main}{seconds && <span>{seconds}</span>}</time>
}

function Activity({ activity, art, playing, failed }) {
  const { kind, text, level } = activity
  if (kind === 'music') {
    return <Song art={art} title={failed ? '操作未完成' : text} playing={playing}/>
  }
  const Icon = icons[kind]
  return <>
    <Icon className="clock-icon" size={16} strokeWidth={2.2} aria-hidden="true"/>
    {kind !== 'brightness' && kind !== 'volume' &&
      <span className="clock-note-text">{text}</span>}
    {level != null && <>
      <span className="clock-track" aria-hidden="true"><span style={{ width: level + '%' }}/></span>
      <span className="clock-value">{level}%</span>
    </>}
  </>
}

function Satellite({ badge, motion }) {
  const update = badge.kind === 'update'
  const label = badge.description || badge.text
  return <button className="clock-badge" data-kind={badge.kind} data-motion={motion}
    data-island-panel={panelFor[badge.kind]} title={label} aria-label={label}>
    {update ? <>
      <svg viewBox="0 0 24 24" width="24" height="24" fill="none" stroke="currentColor" strokeWidth="1.9" aria-hidden="true">
        <circle cx="12" cy="12" r="9.5" opacity=".25"/>
        <circle cx="12" cy="12" r="9.5" pathLength="100" strokeDasharray={badge.level + ' 100'}
          strokeLinecap="round" transform="rotate(-90 12 12)"/>
      </svg>
      <ArrowDown size={13} strokeWidth={2.8} aria-hidden="true"/>
    </> : <Timer size={17} strokeWidth={2.25} aria-hidden="true"/>}
  </button>
}

export default function StatusClock({ clock, now, prefs, devices, power, media = {}, shelfCount, deadline,
  updateProgress, dropNotice, moving, draggingClock, opened, call, open }) {
  const [hover, setHover] = useState(false)
  const [overSong, setOverSong] = useState(false)
  const intent = useRef()
  const [keyboard, setKeyboard] = useState(false)
  const [dropping, setDropping] = useState(false)
  const [failed, setFailed] = useFailure(media)
  useEffect(() => {
    if (moving) { setHover(false); setOverSong(false); setKeyboard(false); setDropping(false) }
  }, [moving])
  const change = useClockNotice(devices, power?.charging, shelfCount)
  const notice = dropNotice || change
  const activities = liveActivities({ media, mediaEnabled: prefs.islandMusic,
    deadline, updateProgress, now: now.getTime() })
  const art = useIslandArt(activities[0]?.kind === 'music' ? media : null, call)
  const expanded = hover || keyboard
  const activity = clockContent({ activities, notice, moving, dropping, detail: expanded || opened })
  const { kind, badges } = activity
  const date = kind === 'date' ? formatClock(now, { ...prefs, dateFormat: 'long', showWeekday: true }).date : clock.date
  const motion = prefs.motion && !moving
  // Rebase the lens on both edges of a file drag. Animating the clipped
  // gradient through every intermediate width can stall the shared renderer.
  // Keep the note animation, and restore normal expansion for other events.
  const fileCue = (dropNotice || dropping) && document.documentElement.dataset.compositor === 'webview2'
  const shell = useCapsule(motion && !fileCue)
  const hasNote = !!activity.text
  const controls = kind === 'music' && (overSong || keyboard)
  // Don't slide a skip button underneath an immediate click on the track.
  // Crossing the time or a satellite should never expand playback controls.
  useEffect(() => {
    if (kind !== 'music') setOverSong(false)
    return () => clearTimeout(intent.current)
  }, [kind])
  const noteLabel = activity.description || [activity.text, activity.level != null && activity.level + '%'].filter(Boolean).join(' ')
  const prepare = expanded && kind === 'date'
  useLayoutEffect(() => {
    if (!prepare) return
    call('prime-clock', true)
    return () => { call('prime-clock', false) }
  }, [prepare, call])

  function drag(e) {
    if (!e.dataTransfer.types.includes('Files')) return
    e.preventDefault()
    e.stopPropagation()
    e.dataTransfer.dropEffect = 'copy'
    setDropping(true)
  }

  function activate(e) {
    if (moving || e.target.closest('.clock-controls')) return
    const panel = e.target.closest('[data-island-panel]')?.dataset.islandPanel || 'calendar'
    if (panel === 'update') call('open-update')
    else open(e, panel)
  }

  return <div className="status-clock" data-action="calendar" data-island-theme={prefs.islandTheme} data-moving={draggingClock || undefined}
    role="group" aria-label="动态状态和日历" data-press={motion && prefs.clickMotion}
    onMouseEnter={() => { if (!moving) setHover(true) }}
    onMouseOver={e => {
      clearTimeout(intent.current)
      if (!moving && !controls && kind === 'music' && e.target.closest('.clock-note')) {
        intent.current = setTimeout(() => setOverSong(true), 135)
      }
    }}
    onPointerDown={() => clearTimeout(intent.current)}
    onMouseLeave={() => { clearTimeout(intent.current); setHover(false); setOverSong(false) }}
    onFocus={e => { if (e.target.matches(':focus-visible')) setKeyboard(true) }}
    onBlur={e => { if (!e.currentTarget.contains(e.relatedTarget)) setKeyboard(false) }}
    onContextMenu={e => { e.preventDefault(); call('settings-link', 'calendar') }}
    onClick={activate} onDragEnter={drag} onDragOver={drag}
    onDragLeave={e => { if (!e.currentTarget.contains(e.relatedTarget)) setDropping(false) }}
    onDrop={e => {
      e.preventDefault()
      e.stopPropagation()
      setDropping(false)
      if (e.dataTransfer.files.length) window.dock.storeFiles(Array.from(e.dataTransfer.files))
    }}>
    <div ref={shell} className="clock-shell" data-kind={kind} data-motion={motion} data-controls={controls}
      style={kind === 'music' ? { '--clock-accent': art.tint } : undefined}>
      <div className="clock-lens" aria-hidden="true">
        {prefs.islandTheme === 'glass' && <GlassCard material="tinted" optics={glassLight}
          className="absolute inset-0 rounded-full bg-[#0a233c] opacity-[.61]"/>}
      </div>
      {hasNote && <button className="clock-note" data-island-panel={panelFor[kind]}
        aria-label={noteLabel} title={noteLabel}
        aria-live={notice ? 'polite' : undefined}>
        <Activity activity={activity} art={art} playing={media.playing} failed={failed}/>
      </button>}
      {controls && <span className="clock-controls">
        <Transport media={media} size={14} call={call} clickMotion={motion && prefs.clickMotion && !reducedMotion.matches} onResult={setFailed}/>
      </span>}
      <button className="clock-time" data-island-panel="calendar" aria-pressed={opened}
        aria-label={clock.time + ' · 打开日历与天气'} title="日历与天气 · 拖动调整位置 · 右键打开日期和时间设置">
        {!hasNote && <Dial now={now} seconds={prefs.showSeconds}/>}
        {!hasNote && date && <span className="clock-date" key={kind}>{date}</span>}
        {!hasNote && date && <span className="clock-dot" aria-hidden="true"/>}
        <Time value={clock.time}/>
      </button>
    </div>
    {badges.map(badge => <Satellite key={badge.kind} badge={badge} motion={motion}/>)}
  </div>
}
