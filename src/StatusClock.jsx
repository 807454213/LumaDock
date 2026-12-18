import { useEffect, useLayoutEffect, useRef, useState } from 'react'
import { BatteryCharging, CalendarDays, Layers, Music2, Sun, Volume2, VolumeX } from 'lucide-react'
import { GlassCard } from '@/components/liquid-glass/glass-card'
import { clockChange, rememberClock } from './clock-status.mjs'
import { formatClock } from './clock.mjs'
import './status-clock.css'

const icons = { volume: Volume2, mute: VolumeX, brightness: Sun, music: Music2, shelf: Layers, battery: BatteryCharging }
const optics = {
  bendMode: 'bezel', light: 0.54, rimShine: 0.63,
  borderColor: '#ffffff', borderWidth: 0.8, borderAlpha: 0.28,
}
const reducedMotion = window.matchMedia('(prefers-reduced-motion: reduce)')

function useClockNotice({ volume, muted, brightness }, media, charging, shelfCount) {
  const { playing, title, artist } = media || {}
  const [notice, show] = useState(null)
  const last = useRef(null)
  const timeout = useRef()
  useEffect(() => {
    const next = { volume, muted, brightness, charging, shelfCount, title, artist, playing }
    const change = clockChange(last.current, next)
    last.current = rememberClock(last.current, next)
    if (!change) return
    clearTimeout(timeout.current)
    show(change)
    timeout.current = setTimeout(() => show(null), 2000)
  }, [volume, muted, brightness, charging, shelfCount, title, artist, playing])
  useEffect(() => () => clearTimeout(timeout.current), [])
  return notice
}

function Notice({ notice }) {
  const { kind, text, level } = notice
  const Icon = icons[kind]
  return <span className="clock-note" role="status">
    <Icon size={15} strokeWidth={2.2}/>
    <span className="clock-note-text">{text}</span>
    {level != null && <>
      <span className="clock-track" aria-hidden="true"><span style={{ transform: 'scaleX(' + level / 100 + ')' }}/></span>
      <span className="clock-value">{level}%</span>
    </>}
  </span>
}

export default function StatusClock({ clock, now, prefs, devices, power, media, shelfCount, moving, opened, light }) {
  const [hover, setHover] = useState(false)
  useEffect(() => { if (moving) setHover(false) }, [moving])
  const notice = useClockNotice(devices, media, power?.charging, shelfCount)
  const kind = moving ? 'idle' : notice?.kind || (hover || opened ? 'date' : 'idle')
  const detail = kind === 'date'
  const date = detail ? formatClock(now, { ...prefs, dateFormat: 'long' }).date : clock.date
  const lens = useRef(null)
  const lastWidth = useRef(0)
  const motion = prefs.motion && !moving

  // Lay out at the final width once. Only the wrapper animates, so the WebGL
  // backing surface and the toolbar's free-position layout need no frame loop.
  useLayoutEffect(() => {
    const node = lens.current
    const before = lastWidth.current
    const width = node.offsetWidth
    lastWidth.current = width
    if (!motion || !before || !width || before === width || reducedMotion.matches) return
    const animation = node.animate([
      { transform: 'scaleX(' + before / width + ')' },
      { transform: 'scaleX(' + (width > before ? 1.018 : 0.986) + ')', offset: 0.72 },
      { transform: 'scaleX(1)' },
    ], { duration: 325, easing: 'cubic-bezier(.22,.8,.26,1)' })
    return () => animation.cancel()
  }, [kind, date, motion, prefs.timeFormat, prefs.showSeconds])

  return <span className="clock-shell" data-kind={kind} data-motion={motion}
    onMouseEnter={() => { if (!moving) setHover(true) }} onMouseLeave={() => setHover(false)}>
    <span ref={lens} className="clock-lens" aria-hidden="true">
      <GlassCard material="tinted" optics={optics}
        className={'clock-glass rounded-full ' + (light ? 'bg-[#f9fdff]/75' : 'bg-[#101b2e]/70')} />
    </span>
    {notice && !moving ? <Notice key={kind} notice={notice}/> : date && (
      <span className="clock-date" key={kind}>{detail && <CalendarDays size={14}/>}{date}</span>
    )}
    <time data-click-glyph="">{clock.time}</time>
  </span>
}
