import React, { useEffect, useState, useRef } from 'react'
import {
  BatteryFull,
  BatteryCharging,
  Bluetooth,
  BluetoothOff,
  Monitor,
  Orbit,
  Settings2,
  Sun,
  Volume2,
  VolumeX,
  Wifi,
  WifiOff,
  SlidersHorizontal,
  ChevronLeft,
  ChevronRight,
  X,
} from './icons/system'
import { GlassCard, GlassButton } from '@/components/liquid-glass'
import { Switch } from '@/components/liquid-glass/controls/Switch'
import './finder.css'
import settingsLinks from '../settings-links.json'
import Connections from './Connections'
import Hardware, { Meter } from './Hardware'
import useStatus from './useStatus'
import { formatClock } from './clock.mjs'

const colors = {
  ocean: 'bg-[#19324c]',
  pearl: 'bg-[#f4f8ff]',
  ink: 'bg-[#10121b]',
}
const titles = { bluetooth: '蓝牙', wifi: 'Wi-Fi' }

function useDirect(devices, call) {
  const recent = useRef({})
  return (key, value, relative = false) => {
    if (devices[key] == null) return
    const prior = recent.current[key]
    const now = Date.now()
    if (relative) {
      const base = prior && now - prior.time < 450 ? prior.value : devices[key]
      value = Math.max(0, Math.min(100, value + base))
    }
    recent.current[key] = { value, time: now }
    call('device', { key, value })
  }
}

export default function Finder({ active, devices: d, call, prefs, quickOpen, quickMode }) {
  const { now, power } = useStatus(prefs.showSeconds && !prefs.barLayout.hidden.includes('calendar'))
  const set = useDirect(d, call)
  const clock = formatClock(now, prefs)
  const open = (e, mode = 'controls') => {
    const r = e.currentTarget.getBoundingClientRect()
    call('quick', { mode, x: r.left + r.width / 2 })
  }
  const wheel = (key, e) => {
    if (!e.deltaY) return
    const delta = e.deltaY < 0 ? 2 : -2
    if (key === 'brightness') return call('device', { key, delta })
    set(key, delta, true)
  }
  const muted = d.muted || d.volume === 0
  const selected = key => ({ 'aria-pressed': quickOpen && quickMode === key })
  const skin = prefs.theme === 'pearl' && prefs.barOpacity > 45 ? 'light' : 'dark'

  function button(action, tooltip, Icon, fn, children, extra = {}) {
    const reading =
      action === 'brightness'
        ? d.brightness
        : action === 'volume'
          ? d.volume
          : action === 'battery'
            ? power?.value
            : null
    if (reading != null && !prefs[action + 'Percent']) {
      const value = action === 'volume' && d.muted ? '静音' : reading + '%'
      tooltip = value + ' · ' + tooltip
    }
    return (
      <button
        key={action}
        data-action={action}
        aria-label={tooltip}
        title={tooltip + ' · 右键打开' + settingsLinks[action][0] + '设置'}
        onClick={fn}
        onContextMenu={e => {
          e.preventDefault()
          call('settings-link', action)
        }}
        {...extra}
      >
        {Icon && <Icon size={prefs.barIconSize} strokeWidth={2.05} />}
        {children}
      </button>
    )
  }

  const entries = {
    active: (
      <strong key="active" data-action="active">
        {active === '桌面' ? '访达' : active || 'Luma Dock'}
      </strong>
    ),
    menu: button('menu', 'Luma 菜单', Orbit, () => call('system', 'menu')),
    desktop: button('desktop', '显示桌面', Monitor, () => call('system', 'desktop'), <span>显示桌面</span>),
    settings: button('settings', 'Luma 外观与行为', null, () => call('system', 'settings'), '偏好设置'),
    brightness: button(
      'brightness',
      '查看所有显示器，滚轮调主屏亮度',
      Sun,
      e => open(e, 'brightness'),
      prefs.brightnessPercent && <span>{d.brightness ?? '–'}%</span>,
      { ...selected('brightness'), onWheel: e => wheel('brightness', e) },
    ),
    volume: button(
      'volume',
      '选择声音输出，滚轮调节音量',
      muted ? VolumeX : Volume2,
      e => open(e, 'volume'),
      prefs.volumePercent && <span>{d.muted ? '静音' : (d.volume ?? '–') + '%'}</span>,
      { ...selected('volume'), onWheel: e => wheel('volume', e) },
    ),
    bluetooth: button(
      'bluetooth',
      '查看蓝牙设备与连接',
      d.bluetooth ? Bluetooth : BluetoothOff,
      e => open(e, 'bluetooth'),
      null,
      selected('bluetooth'),
    ),
    wifi: button(
      'wifi',
      '查看和切换 Wi-Fi 网络',
      d.wifi ? Wifi : WifiOff,
      e => open(e, 'wifi'),
      null,
      selected('wifi'),
    ),
    battery: button(
      'battery',
      '查看当前工作模式与电源计划',
      power?.charging ? BatteryCharging : BatteryFull,
      e => open(e, 'battery'),
      prefs.batteryPercent && power && <span>{power.value}%</span>,
      selected('battery'),
    ),
    controls: button('controls', '控制中心', SlidersHorizontal, e => open(e), null, selected('controls')),
    calendar: button(
      'calendar',
      '月历',
      null,
      e => open(e, 'calendar'),
      <>
        {clock.date && <span>{clock.date}</span>}
        <time>{clock.time}</time>
      </>,
    ),
  }

  const { left, right, hidden } = prefs.barLayout
  function group(keys) {
    const visible = keys.filter(key => !hidden.includes(key))
    return visible.map((key, index) => (
      <React.Fragment key={key}>
        {index > 0 && (key === 'calendar' || visible[index - 1] === 'active') && <i />}
        {entries[key]}
      </React.Fragment>
    ))
  }

  return (
    <header className={'finder ' + skin} style={{ '--bar-gap': prefs.barGap + 'px' }}>
      <GlassCard
        material="tinted"
        className={'finder-glass rounded-[12px] ' + colors[prefs.theme]}
        style={{ opacity: prefs.barOpacity / 100 }}
      />
      <nav>{group(left)}</nav>
      <nav className="right-tools">
        {d.error && <button onClick={e => open(e)}>未应用更改</button>}
        {group(right)}
      </nav>
    </header>
  )
}

function Month({ now }) {
  const [delta, move] = useState(0)
  const first = new Date(now.getFullYear(), now.getMonth() + delta, 1)
  const start = (first.getDay() + 6) % 7
  return (
    <div className="month">
      <div className="month-head">
        <strong>
          {first.getFullYear()} 年 {first.getMonth() + 1} 月
        </strong>
        <button onClick={() => move(delta - 1)} aria-label="上月">
          <ChevronLeft size={18} />
        </button>
        <button onClick={() => move(0)}>今天</button>
        <button onClick={() => move(delta + 1)} aria-label="下月">
          <ChevronRight size={18} />
        </button>
      </div>
      <div className="month-days">
        {[...'一二三四五六日'].map(t => (
          <b key={t}>{t}</b>
        ))}
        {Array.from({ length: 42 }, (_, i) => {
          const date = new Date(first.getFullYear(), first.getMonth(), i - start + 1)
          const cls =
            date.toDateString() === now.toDateString()
              ? 'today'
              : date.getMonth() === first.getMonth()
                ? ''
                : 'other'
          return (
            <span key={i} className={cls}>
              {date.getDate()}
            </span>
          )
        })}
      </div>
    </div>
  )
}

export function QuickPanel({ devices: d, call, quickMode, quickOpen, hardware }) {
  const { now, power } = useStatus()
  const set = useDirect(d, call)
  const cal = quickMode === 'calendar'
  const [pending, setPending] = useState({})

  useEffect(() => {
    if (!quickOpen) setPending({})
  }, [quickOpen])

  if (['volume', 'brightness', 'battery'].includes(quickMode)) {
    return quickOpen ? (
      <Hardware key={quickMode} mode={quickMode} data={hardware?.[quickMode]} call={call} d={d} />
    ) : null
  }
  if (['wifi', 'bluetooth'].includes(quickMode)) {
    return (
      <main className="quick">
        <GlassCard className="panel-glass rounded-[25px] bg-[#f2f7ff]/95" material="tinted" />
        {quickOpen && (
          <Connections key={quickMode} mode={quickMode} devices={d} call={call} onClose={() => call('dismiss')} />
        )}
      </main>
    )
  }

  return (
    <main className={'quick ' + (cal ? 'calendar-panel' : '')}>
      <GlassCard className="panel-glass rounded-[25px] bg-[#f2f7ff]/95" material="tinted" />
      <div className="panel-content">
        <div className="quick-heading">
          <h1>{cal ? '日历' : '控制中心'}</h1>
          {!cal && power && (
            <span>
              {power.charging ? (power.value === 100 ? '已充满' : '充电中') : '电池供电'} · {power.value}%
            </span>
          )}
          <button aria-label="关闭" onClick={() => call('dismiss')}>
            <X size={17} />
          </button>
        </div>
        {cal ? (
          <Month now={now} />
        ) : (
          <>
            <div className="radios">
              {['wifi', 'bluetooth'].map(k => {
                const Icon = k === 'wifi' ? (d[k] ? Wifi : WifiOff) : d[k] ? Bluetooth : BluetoothOff
                return (
                  <GlassButton
                    key={k}
                    size="lg"
                    material="tinted"
                    className={d[k] ? 'bg-blue-600 text-white' : 'bg-slate-200 text-slate-700'}
                    disabled={d[k] == null || pending[k]}
                    icon={<Icon />}
                    iconPosition="start"
                    onClick={() => {
                      setPending(prev => ({ ...prev, [k]: true }))
                      set(k, !d[k])
                      setTimeout(() => setPending(prev => ({ ...prev, [k]: false })), 1100)
                    }}
                  >
                    {titles[k]} {pending[k] ? '…' : d[k] == null ? '不可用' : d[k] ? '开' : '关'}
                  </GlassButton>
                )
              })}
            </div>
            <section className="levels">
              <Meter
                label="主屏亮度"
                value={d.brightness}
                icon={Sun}
                disabled={!d.brightnessWritable}
                write={v => set('brightness', v)}
              />
              <Meter
                label={d.muted ? '已静音' : '音量'}
                icon={d.muted ? VolumeX : Volume2}
                value={d.volume}
                action={() => set('muted', !d.muted)}
                write={v => set('volume', v)}
              />
            </section>
            <section className="mini-switches">
              <Switch
                labelSide="left"
                size="sm"
                name="mute"
                label="静音"
                theme="light"
                disabled={d.muted == null}
                checked={!!d.muted}
                onChange={v => set('muted', v)}
              />
              <Switch
                labelSide="left"
                size="sm"
                name="awake"
                label="保持屏幕常亮"
                theme="light"
                checked={!!d.awake}
                onChange={v => set('awake', v)}
              />
            </section>
            <footer>
              {d.error ? (
                <span className="problem">更改未生效，请检查设备或系统权限</span>
              ) : (
                <span>滚动顶部栏图标可调亮度和音量</span>
              )}
              <button
                title="Luma 偏好设置"
                onClick={() => {
                  call('dismiss')
                  call('system', 'settings')
                }}
              >
                <Settings2 size={17} />
              </button>
            </footer>
          </>
        )}
      </div>
    </main>
  )
}
