const { contextBridge, ipcRenderer, webUtils } = require('electron')

// Only the Dock can create the fixed, local panel. The main process checks
// the request and supplies all window options, including sandboxing.
if (location.hash === '#quick') window.opener = null

contextBridge.exposeInMainWorld('dock', {
  call: (...args) => ipcRenderer.invoke('dock', ...args),
  onWarm: fn => {
    if (location.hash === '#dock') ipcRenderer.on('prewarm-quick', (_, action) => fn(action))
  },
  listen: fn => {
    const receive = (_, data) => fn(data)
    ipcRenderer.on('state', receive)
    return () => ipcRenderer.removeListener('state', receive)
  },
  onInputLevel: (id, fn) => {
    const receive = (_, source, level) => { if (source === id) fn(level) }
    ipcRenderer.on('input-level', receive)
    return () => ipcRenderer.removeListener('input-level', receive)
  },
  onVolumeFeedback: fn => { ipcRenderer.on('volume-feedback', (_, volume) => fn(volume)) },
  onShelfDrag: fn => {
    const receive = (_, active) => fn(active)
    ipcRenderer.on('shelf-dragging', receive)
    return () => ipcRenderer.removeListener('shelf-dragging', receive)
  },
  storeFolders: files => ipcRenderer.invoke('dock', 'folders-drop', files.map(f => webUtils.getPathForFile(f))),
  storeFiles: files => ipcRenderer.invoke('dock', 'shelf-drop', files.map(f => webUtils.getPathForFile(f))),
  dragFiles: paths => ipcRenderer.invoke('shelf-drag', paths),
  recycle: files => ipcRenderer.invoke('dock', 'recycle', files.map(f => webUtils.getPathForFile(f))),
  drop: files => ipcRenderer.invoke('dock', 'drop', files.map(f => webUtils.getPathForFile(f))),
})
