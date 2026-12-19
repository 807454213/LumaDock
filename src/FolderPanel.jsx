import React, { useEffect, useRef, useState } from 'react'
import { Folder, FolderPlus, Minus, Plus, X } from 'lucide-react'

export default function FolderPanel({ paths, shortcut, call, previewing = false }) {
  const [hover, setHover] = useState(false)
  // Enter and leave may be delivered before React commits the hover state.
  const inside = useRef(false)
  const [busy, setBusy] = useState(false)
  const [result, setResult] = useState(null)
  const message = result?.message
  const [preview, setPreview] = useState(null)
  const previewPath = paths.includes(preview) ? preview : paths[0]
  const dragging = previewing || hover
  function dragOver(e) {
    if (!e.dataTransfer.types.includes('Files')) return
    e.preventDefault()
    e.dataTransfer.dropEffect = busy ? 'none' : 'copy'
    if (busy) return
    if (!inside.current) {
      inside.current = true
      setHover(true)
      if (previewing) {
        setResult(null)
        call('file-hover', true)
      }
    }
    // Native file drags don't fire mouseenter on the folder buttons.
    const index = e.target.closest('[data-folder-index]')?.dataset.folderIndex
    if (index != null) setPreview(paths[index])
  }
  function leave(dropped = false) {
    inside.current = false
    setHover(false)
    if (previewing && !dropped) call('file-hover', false)
  }
  async function act(action, value) {
    if (busy) return
    setBusy(true)
    setResult(null)
    try {
      setResult(action === 'drop'
        ? await window.dock.storeFolders(value)
        : await call('folder-shortcut', { action, path: value }))
    } catch {
      setResult({ message: '操作未完成，请重试。' })
    } finally {
      setBusy(false)
    }
  }

  useEffect(() => {
    if (!message) return
    if (previewing) {
      // Start the reading interval after React commits the actual message,
      // then reuse the existing leave path to restore the original shelf.
      const timer = setTimeout(() => call('file-hover', false), 1800)
      return () => clearTimeout(timer)
    }
    if (!result.added) return
    const timer = setTimeout(() => setResult(null), 2100)
    return () => clearTimeout(timer)
  }, [result, message, previewing, call])

  useEffect(() => {
    if (previewing) return
    function openByNumber(event) {
      if (event.defaultPrevented || event.isComposing || event.repeat || busy ||
          event.ctrlKey || event.altKey || event.metaKey || event.shiftKey || !/^[1-9]$/.test(event.key)) return
      const path = paths[Number(event.key) - 1]
      if (path) {
        event.preventDefault()
        act('open', path)
      }
    }
    window.addEventListener('keydown', openByNumber)
    return () => window.removeEventListener('keydown', openByNumber)
  }, [paths, busy, call, previewing])

  return <section className="panel-content folder-panel" aria-label="常用文件夹"
    data-preview={previewing || undefined} data-drag={dragging || undefined}
    onDragEnter={dragOver} onDragOver={dragOver}
    onDragLeave={e => { if (inside.current && !e.currentTarget.contains(e.relatedTarget)) leave() }}
    onDrop={e => {
      e.preventDefault()
      const files = Array.from(e.dataTransfer.files)
      leave(files.length > 0)
      if (files.length) act('drop', files)
    }}>
    <header className="folder-heading">
      <h1>常用文件夹</h1>
      {dragging ? <span className="folder-drop"><FolderPlus size={14}/>拖入文件夹收藏</span> : <>
        {shortcut && <kbd title="打开或收起面板">{shortcut}</kbd>}
        {paths.length > 0 && <button className="folder-add" title="添加文件夹" aria-label="添加文件夹"
          disabled={busy} onClick={() => act('add')}><Plus size={16}/></button>}
        <button title="关闭" aria-label="关闭" onClick={() => call('dismiss')}><X size={15}/></button>
      </>}
    </header>
    {paths.length ? <ul className="folder-list" style={{gridTemplateRows: `repeat(${Math.ceil(paths.length / 2)}, ${previewing ? 45 : 30}px)`}}>
      {paths.map((path, i) => {
        const name = path.replace(/[\\/]+$/, '').split(/[\\/]/).pop() || path
        const parent = previewing && path.slice(0, path.lastIndexOf(name))
        return <li key={path} data-folder-index={i} data-highlight={hover && preview === path || undefined}
          onMouseEnter={() => setPreview(path)} onFocus={() => setPreview(path)}>
          <button className="folder-open" title={path} aria-label={name + '，' + path} disabled={busy}
            onClick={() => act('open',path)}>
            {!previewing && i < 9 ? <kbd aria-hidden="true">{i + 1}</kbd> : <Folder size={15}/>}
            {previewing ? <span><strong>{name}</strong><small><bdi dir="ltr">{parent || path}</bdi></small></span> : <strong>{name}</strong>}
          </button>
          {!dragging && <button className="folder-remove" title="从列表移除" aria-label={'移除 ' + name} disabled={busy}
            onClick={() => act('remove',path)}><Minus size={13}/></button>}
        </li>
      })}
    </ul> : <button className="folder-empty folder-add" disabled={busy} onClick={() => act('add')}>
      <FolderPlus size={16}/><span role="status">{message || '添加或拖入文件夹'}</span>
    </button>}
    {!hover && message && paths.length > 0 ? <div role="status" className="folder-message" title={message} data-success={!!result.added}>{message}</div> :
      previewPath && <div className="folder-path" title={previewPath}><Folder size={12}/><span><bdi dir="ltr">{previewPath}</bdi></span></div>}
  </section>
}
