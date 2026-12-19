import { useState, useEffect } from 'react'
import {
  Layers, Power, Clock3, RotateCw, Moon, LockKeyhole, X, FolderPlus, FilePlus2, File,
  FolderSearch, RefreshCw, Trash2, ArrowUpRight, Check, Pencil, Ungroup, LayoutGrid,
} from 'lucide-react'
import { GlassCard } from '@/components/liquid-glass/glass-card'
import DockIcon from './icons/DockIcon'
import './utilities.css'

const modes = {
  shelf: ['文件暂存架', Layers], power: ['快捷电源菜单', Power],
  trash: ['回收站', Trash2], group: ['应用分组', LayoutGrid],
}

function Shelf({ paths, call }) {
  const [selected, select] = useState([])
  const [message, setMessage] = useState('')
  const [hover, setHover] = useState(false)
  const act = async (action, value) => {
    if (action === 'clear') select([])
    if (action === 'remove') select(selected.filter(p => p !== value))
    setMessage(await call('shelf', { action, value }) || '')
  }
  const toggle = p => select(selected.includes(p) ? selected.filter(v => v !== p) : [...selected, p])
  const all = selected.length === paths.length
  return <div className="file-shelf" data-hover={hover}
    onDragOver={e => {
      e.preventDefault()
      if (e.dataTransfer.types.includes('Files')) { e.dataTransfer.dropEffect = 'copy'; setHover(true) }
    }}
    onDragLeave={e => { if (!e.currentTarget.contains(e.relatedTarget)) setHover(false) }}
    onDrop={async e => {
      e.preventDefault()
      setHover(false)
      if (!e.dataTransfer.files.length) return
      setMessage(await window.dock.storeFiles(Array.from(e.dataTransfer.files)) || '')
    }}>
    <div className="utility-actions">
      <button onClick={() => act('add')}><FilePlus2/>添加文件</button>
      <button onClick={() => act('folder')}><FolderPlus/>文件夹</button>
      <button disabled={!paths.length} onClick={() => select(all ? [] : paths)}>{all && paths.length ? '取消全选' : '全选'}</button>
    </div>
    <div className="files-list">
      {!paths.length && <div className="shelf-empty">
        <Layers size={34} strokeWidth={1.45}/>
        <strong>拖放文件或文件夹到这里</strong>
        <span>需要时，可一次拖出多个项目</span>
      </div>}
      {paths.map(p => {
        const name = p.split(/[\\/]/).filter(Boolean).pop()
        const checked = selected.includes(p)
        return <div className="shelf-row" key={p} data-selected={checked} draggable
          onDragStart={async e => {
            e.preventDefault()
            setMessage(await window.dock.dragFiles(checked ? selected : [p]) || '')
          }}>
          <button className="file-path" aria-pressed={checked} onClick={() => toggle(p)} title={p}>
            {checked ? <Check size={17}/> : <File size={17}/>}
            <span>{name}<small>{p}</small></span>
          </button>
          <button className="tiny" title="在资源管理器中定位" onClick={() => act('locate', p)}><FolderSearch/></button>
          <button className="tiny" title="移出暂存架" onClick={() => act('remove', p)}><X/></button>
        </div>
      })}
    </div>
    <div className="utility-bottom">
      <span>{message || (selected.length ? '已选 ' + selected.length + ' 项 · 拖出已选项目' : '仅保存路径，移除不会删除原文件')}</span>
      <button disabled={!paths.length} onClick={() => act('clear')}>清空</button>
    </div>
  </div>
}

function PowerMenu({ deadline, call }) {
  const [minutes, setMinutes] = useState('30')
  const [busy, setBusy] = useState(false)
  async function act(action) {
    setBusy(true)
    try { await call('power', { action, minutes: Number(minutes) }) }
    finally { setBusy(false) }
  }
  const actions = [['shutdown', '关机', Power], ['restart', '重启', RotateCw], ['sleep', '睡眠', Moon], ['lock', '锁屏', LockKeyhole]]
  return <>
    <div className="power-grid">
      {actions.map(([key, label, Icon]) =>
        <button key={key} disabled={busy} onClick={() => act(key)}><Icon size={22}/>{label}</button>)}
    </div>
    <div className="shutdown-timer">
      <strong><Clock3 size={16}/>定时关机</strong>
      {deadline ? <div className="timer-actions">
        <b>{new Date(deadline).toLocaleString('zh-CN', { month: 'numeric', day: 'numeric', hour: '2-digit', minute: '2-digit' })} 关机</b>
        <button onClick={() => act('cancel')}>取消定时</button>
      </div> : <form className="timer-actions" onSubmit={e => { e.preventDefault(); act('schedule') }}>
        {[15, 30, 60].map(n => <button type="button" key={n} aria-pressed={minutes === String(n)} onClick={() => setMinutes(String(n))}>{n}</button>)}
        <input type="number" min="1" max="1440" step="1" required value={minutes} onChange={e => setMinutes(e.target.value)} aria-label="定时关机分钟数"/>分钟
        <button className="primary" disabled={busy}>启动</button>
      </form>}
      <small>请先保存文件。退出或更新 Luma Dock 会取消定时。</small>
    </div>
    <div className="utility-bottom">
      <button onClick={() => call('system', 'menu')}>Luma 菜单</button>
      <button onClick={() => call('system', 'settings')}>偏好设置<ArrowUpRight size={13}/></button>
    </div>
  </>
}

function bytes(value) {
  const index = Math.min(4, Math.floor(Math.log(Math.max(1, value)) / Math.log(1024)))
  return Number((value / 1024 ** index).toFixed(1)) + ' ' + ['B', 'KB', 'MB', 'GB', 'TB'][index]
}

function Trash({ call }) {
  const [info, setInfo] = useState()
  const [busy, setBusy] = useState(true)
  async function refresh(action, files) {
    setBusy(true)
    try {
      if (action === 'drop') await window.dock.recycle(files)
      if (action === 'empty') await call('trash', 'empty')
      setInfo(await call('trash', 'info') || null)
    } finally { setBusy(false) }
  }
  useEffect(() => { refresh() }, [])
  return <div className="trash-info" onDragOver={e => e.preventDefault()}
    onDrop={e => { e.preventDefault(); if (!busy) refresh('drop', Array.from(e.dataTransfer.files)) }}>
    <div className="trash-total">
      <Trash2 size={32} strokeWidth={1.55}/>
      <div><strong>{info ? bytes(info.bytes) : busy ? '正在统计…' : '暂时无法读取'}</strong>
        <small>{info ? info.count + ' 个项目 · ' : ''}拖入文件可移到回收站</small>
      </div>
      <button className="tiny" title="刷新" disabled={busy} onClick={() => refresh()}><RefreshCw/></button>
    </div>
    <div className="utility-actions">
      <button className="primary" onClick={() => call('trash', 'open')}>打开回收站<ArrowUpRight/></button>
      <button disabled={busy || !info?.count} className="danger" onClick={() => refresh('empty')}>清空回收站</button>
    </div>
  </div>
}

function Group({ group, pack, call }) {
  const [name, setName] = useState(group.name)
  const [editing, edit] = useState(false)
  const change = (action, source) => call('group', { action, source, name })
  return <>
    <div className="group-grid">
      {group.members.map(item => <div key={item.path}>
        <button className="group-app" title={item.name} onClick={() => call('open', item.path)}
          onContextMenu={e => { e.preventDefault(); call('menu', item.path) }}>
          <span className="group-icon"><DockIcon item={item} pack={pack}/></span>
          <span>{item.name}</span>
        </button>
        <button className="extract tiny" title="移回 Dock" onClick={() => change('extract', item.path)}><X/></button>
      </div>)}
    </div>
    {editing ? <form className="rename-group" onSubmit={async e => {
      e.preventDefault()
      if (await change('rename')) edit(false)
    }}>
      <input autoFocus value={name} aria-label="分组名称" maxLength={32} onChange={e => setName(e.target.value)}/>
      <button disabled={!name.trim()} className="primary">保存</button>
      <button onClick={() => edit(false)} type="button">取消</button>
    </form> : <div className="utility-bottom">
      <button onClick={() => { setName(group.name); edit(true) }}><Pencil size={14}/>重命名</button>
      <button onClick={() => change('dissolve')}><Ungroup size={14}/>解散分组</button>
    </div>}
  </>
}

export default function Utilities(props) {
  const { mode, call, group, paths, children } = props
  const [title, Icon] = modes[mode]
  return <main className={children ? 'quick' : 'quick utilities utility-' + mode}>
    <GlassCard className={'panel-glass bg-[#f2f7ff]/95 ' + (children ? 'rounded-[15px]' : 'rounded-[25px]')} material="tinted" />
    <section className="panel-content" hidden={!!children}>
      <div className="quick-heading">
        <Icon size={19}/><h1>{group?.name || title}</h1>
        {mode === 'shelf' && <span>{paths.length} 项</span>}
        <button aria-label="关闭" onClick={() => call('dismiss')}><X size={15}/></button>
      </div>
      {mode === 'shelf' && <Shelf {...props}/>}
      {mode === 'power' && <PowerMenu {...props}/>}
      {mode === 'trash' && <Trash {...props}/>}
      {mode === 'group' && group && <Group {...props}/>}
    </section>
    {children}
  </main>
}
