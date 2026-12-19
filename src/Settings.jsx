import { useState, useEffect } from 'react'
import { ArrowDown, Clock3, PanelTop, Palette, Plus, SlidersHorizontal, PanelBottom, PanelLeft, PanelRight, Shapes } from 'lucide-react'

import DockIcon from './icons/DockIcon'
import BarSettings,{BarPreview} from './BarSettings'
import IconSettings from './icons/IconSettings'
import { GlassButton, GlassCard, GlassTabs } from '@/components/liquid-glass'
import { GlassSelect } from '@/components/liquid-glass/glass-select'
import { RangeSlider } from '@/components/liquid-glass/controls/RangeSlider'
import { Switch } from '@/components/liquid-glass/controls/Switch'
import folderShortcuts from '../folder-shortcuts.json'
import './settings.css'

const icons=import.meta.glob('../personal-icons/*.png',{eager:true,import:'default'})
const examples = [
  ['访达','explorer'],['Microsoft Edge','msedge'],['钉钉','dingtalklauncher'],
  ['QQ','qq'],['哔哩哔哩','哔哩哔哩'],['抖音','douyin']
].map(([name,exe])=>({name,path:exe+'.exe',icon:icons['../personal-icons/'+exe+'.png']}))
const pages = [
  { value: 'appearance', label: '外观', icon: <Palette /> },
  { value: 'icons', label: '图标', icon: <Shapes /> },
  { value: 'bar', label: '顶部栏', icon: <PanelTop /> },
  { value: 'behavior', label: '位置与行为', icon: <SlidersHorizontal /> },
]
const positions = [
  { value: 'left', label: '左侧', icon: <PanelLeft /> },
  { value: 'bottom', label: '底部', icon: <PanelBottom /> },
  { value: 'right', label: '右侧', icon: <PanelRight /> },
]
const themes = [
  { value: 'ocean', label: '海蓝' },
  { value: 'pearl', label: '珍珠白' },
  { value: 'ink', label: '墨黑' },
].map(item => ({ ...item, icon: <span className={'swatch ' + item.value} /> }))

const toggles = [
  ['autoStart', '开机自动启动 Luma Dock'],
  ['hide', '自动隐藏 Dock'],
  ['top', '显示顶部菜单栏'],
  ['volumeFeedback', '调节音量时播放提示音'],
  ['showRunning', '显示未固定的运行中应用'],
  ['preview', '悬停显示窗口预览'],
  ['calendar', '在 Dock 显示日历'],
  ['motion', '悬停时放大图标'],
  ['clickMotion', '点击图标时回弹'],
  ['bounce', '启动应用时跳动'],
  ['minimize', '从 Dock 最小化时收拢窗口'],
]

function downloadSize(download, release) {
  const total = download.stats?.totalBytes ?? release?.size
  if (!total) return ''
  const received = download.stats?.receivedBytes ?? (download.percent === 100 ? total : release.savedBytes || 0)
  const mb = 1024 * 1024
  const packageSize = Math.ceil(total / mb) + ' MB'
  let saved = Math.floor(received / mb) + ' MB'
  if (received >= total) saved = packageSize
  else if (received > 0 && received < 1024) saved = received + ' B'
  else if (received >= 1024 && received < mb) saved = Math.floor(received / 1024) + ' KB'
  return saved + ' / ' + packageSize
}

function downloadSpeed(bytes) {
  if (bytes == null) return '正在测速…'
  if (bytes < 1024) return bytes + ' B/s'
  if (bytes < 1024 * 1024) return (bytes / 1024).toFixed(1) + ' KB/s'
  return (bytes / (1024 * 1024)).toFixed(2) + ' MB/s'
}

function downloadTime(seconds) {
  if (seconds == null) return '—'
  if (seconds < 60) return seconds + ' 秒'
  if (seconds < 3600) {
    const rest = seconds % 60
    return Math.floor(seconds / 60) + ' 分' + (rest ? ' ' + rest + ' 秒' : '钟')
  }
  const minutes = Math.ceil(seconds / 60)
  const rest = minutes % 60
  return Math.floor(minutes / 60) + ' 小时' + (rest ? ' ' + rest + ' 分' : '')
}

function Preview({ prefs, dockOpacity, devices }) {
  const [hovered, hover] = useState(null)
  const magnify = prefs.motion && hovered !== null
  return (
    <div className="dock-sample" aria-hidden="true">
      <BarPreview devices={devices} prefs={prefs}/>
      <div className="sample-strip"
        style={{ gap: Math.round(prefs.gap * 0.75) }}
        onPointerLeave={() => hover(null)}>
        <GlassCard className="sample-surface rounded-[20px]" blur={5} material="tinted"
          style={{ opacity: dockOpacity / 100 }} />
        {examples.slice(0,5).map((item, index) => {
          const distance = Math.abs(index - hovered)
          const scale = magnify ? 1 + (prefs.zoom - 1) * Math.max(0, 1 - distance * 0.65) : 1
          return <span className="sample-icon" key={item.path} onPointerEnter={() => hover(index)}
            style={{ width: prefs.size * 0.7, zIndex: scale > 1 ? Math.round(scale * 10) : 0 }}>
            <span className="sample-art" style={{
              transform: 'translateX(' + (magnify ? Math.sign(index - hovered) * (prefs.zoom - 1) * 60 : 0) + '%) scale(' + scale + ')',
            }}><DockIcon pack={prefs.dockPack} item={item}/></span>
            {(index === 0 || index === 2) && <i />}
          </span>
        })}
      </div>
    </div>
  )
}

export default function Settings({ prefs, call, devices, loginRevision, updateInfo, updateFocus, activeFolderShortcut, displays = [] }) {
  const [page, setPage] = useState(()=>location.hash==='#settings-bar'?'bar':location.hash==='#settings-icons'?'icons':'appearance')
  const progress = updateInfo?.progress
  const release = updateInfo?.available
  const paused = !progress && release?.savedBytes > 0
  const download = paused ? {
    label: '下载已暂停 · v' + release.version,
    percent: Math.floor(release.savedBytes * 100 / release.size),
  } : progress
  const sizeText = download && downloadSize(download, release)
  useEffect(() => { if (progress || updateFocus) setPage("behavior") }, [!!progress, updateFocus])
  useEffect(() => {
    if (page === 'behavior' && updateFocus) document.querySelector('.update-row')?.scrollIntoView({ block: 'nearest' })
  }, [page, updateFocus])
  const { barOpacity = 28, dockOpacity = 48 } = prefs
  const update = key => value => call('pref', { [key]: value })
  const monitors = [
    { value: 'primary', label: '跟随主显示器' },
    ...displays.map(({ id, name }) => ({ value: id, label: name })),
  ]
  const ranges = [
    ['barOpacity', '顶部栏不透明度', 0, 100, 1, barOpacity, '%'],
    ['dockOpacity', 'Dock 不透明度', 0, 100, 1, dockOpacity, '%'],
    ['size', '图标大小', 36, 72, 2, prefs.size, ' px'],
    ['zoom', '悬停放大', 1, 2, 0.1, prefs.zoom, ' ×'],
    ['gap', '图标间距', 6, 18, 1, prefs.gap, ' px'],
  ]
  return (
    <main className="settings" data-palette={prefs.theme}>
      <header>
        <GlassTabs aria-label="设置分类" options={pages} value={page} onValueChange={setPage} />
        <GlassButton material="tinted" className="bg-blue-600 text-white" icon={<Plus />}
          iconPosition="start" onClick={() => call('add')}>添加快捷方式</GlassButton>
      </header>
      {page === 'bar' ? <BarSettings devices={devices} prefs={prefs} call={call}/> : page === 'icons' ? <IconSettings prefs={prefs} call={call} apps={examples}/> : page === 'appearance' ? (
        <section key={page} aria-label="外观">
          <Preview devices={devices} prefs={prefs} dockOpacity={dockOpacity} />
          <div className="option-row">
            <span>玻璃配色</span>
            <GlassTabs aria-label="玻璃配色" options={themes} value={prefs.theme} onValueChange={update('theme')} />
          </div>
          <div className="option-group">
            {ranges.map(([key, label, min, max, step, value, unit]) => (
              <div key={key} className="range-row">
                <RangeSlider label={label} name={key} size="sm" color="#2676ed" theme="light"
                  min={min} max={max} step={step} showValue={false} value={value}
                  onChange={next => update(key)(Number(next.toFixed(1)))} />
                <output>{key === 'zoom' ? value.toFixed(1) : value}{unit}</output>
              </div>
            ))}
          </div>
        </section>
      ) : (
        <section key={page} aria-label="位置与行为">
          <div className="option-row">
            <span>屏幕位置</span>
            <GlassTabs aria-label="屏幕位置" options={positions} value={prefs.position} onValueChange={update('position')} />
          </div>
          <GlassSelect label="常用文件夹快捷键" className="monitor-picker"
            options={[...folderShortcuts.map(key => ({ value:key, label:key })), { value:'off', label:'关闭' }]}
            value={prefs.folderShortcut} onValueChange={value => value && update('folderShortcut')(value)} />
          {prefs.folderShortcut !== 'off' && !activeFolderShortcut &&
            <p role="status">当前快捷键不可用，请选择其他组合。</p>}
          <GlassSelect label="显示器" className="monitor-picker" options={monitors}
            value={prefs.display} placeholder="选择显示器" onValueChange={value => value && update('display')(value)} />
          <div className="option-group">
            <div className="option-row update-row">
              <span>Luma Dock v{updateInfo?.current}</span>
              {progress ? <button disabled={progress.label === '正在重启'} onClick={() => call('cancel-update')}>
                {progress.resumable ? '暂停下载' : '取消更新'}
              </button> : <button disabled={updateInfo?.checking} onClick={() => call('review-update')}>
                {updateInfo?.checking ? '正在检查…' : paused ? '继续下载' : release ? '更新至 v' + release.version : '检查更新'}
              </button>}
            </div>
            {download && <div className="update-progress">
              <div className="update-status">
                <span role="status">{download.label}</span>
                <span className="update-amount">
                  {sizeText && <span className="update-size">{sizeText}</span>}
                  {download.percent}%
                </span>
              </div>
              <progress aria-label="更新下载进度" aria-valuetext={sizeText ? `${download.percent}%，已下载 ${sizeText}` : undefined}
                value={download.percent} max="100" />
              {download.stats && <div className="update-stats">
                <span><ArrowDown size={14} aria-hidden="true" /><span className="sr-only">下载速度</span>{downloadSpeed(download.stats.bytesPerSecond)}</span>
                <span><Clock3 size={13} aria-hidden="true" />预计剩余 {downloadTime(download.stats.remainingSeconds)}</span>
              </div>}
            </div>}
            <div className="toggle-row">
              <Switch labelSide="left" label="自动检查并提醒新版本" name="autoUpdates" checked={prefs.autoUpdates} size="sm"
                color="#2676ed" theme="light" onChange={update('autoUpdates')} />
            </div>
          </div>
          <div className="option-group">
            {toggles.map(([key, label]) => (
              <div className="toggle-row" key={key}>
                <Switch key={key==='autoStart'?loginRevision:key} labelSide="left" label={label} name={key} checked={prefs[key]} size="sm"
                  color="#2676ed" theme="light" onChange={update(key)} />
              </div>
            ))}
          </div>
        </section>
      )}
    </main>
  )
}
