import React, { useState } from 'react'
import { FolderOpen, FolderPlus, Minus, X } from 'lucide-react'

export default function FolderPanel({ paths, call }) {
  const [busy, setBusy] = useState(false)
  const [message, setMessage] = useState('')
  async function act(action, path) {
    if (busy) return
    setBusy(true)
    setMessage('')
    try {
      const result = await call('folder-shortcut', { action, path })
      if (result?.message) setMessage(result.message)
    } catch {
      setMessage('操作未完成，请重试。')
    } finally {
      setBusy(false)
    }
  }

  return <div className="panel-content folder-panel">
    <div className="quick-heading"><FolderOpen size={18}/><h1>常用文件夹</h1>
      <button aria-label="关闭" onClick={() => call('dismiss')}><X size={16}/></button>
    </div>
    {paths.length > 0 && <ul className="folder-list">
      {paths.map(path => {
        const name = path.replace(/[\\/]+$/, '').split(/[\\/]/).pop() || path
        return <li key={path}>
          <button className="folder-open" title={path} disabled={busy} onClick={() => act('open',path)}>
            <FolderOpen size={19}/><span><strong>{name}</strong><small>{path}</small></span>
          </button>
          <button className="folder-remove" title="从列表移除" aria-label={'移除 ' + name} disabled={busy}
            onClick={() => act('remove',path)}><Minus size={15}/></button>
        </li>
      })}
    </ul>}
    <button className="folder-add" disabled={busy} onClick={() => act('add')}><FolderPlus size={17}/>添加文件夹</button>
    {message && <div role="status" className="folder-message">{message}</div>}
  </div>
}
