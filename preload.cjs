const { contextBridge, ipcRenderer, webUtils } = require('electron')

contextBridge.exposeInMainWorld('dock', {
  call: (...args) => ipcRenderer.invoke('dock', ...args),
  listen: fn => ipcRenderer.on('state', (_, data) => fn(data)),
  onInputLevel: (id, fn) => {
    const receive = (_, source, level) => { if (source === id) fn(level) }
    ipcRenderer.on('input-level', receive)
    return () => ipcRenderer.removeListener('input-level', receive)
  },
  onVolumeFeedback: fn => { ipcRenderer.on('volume-feedback', (_, volume) => fn(volume)) },
  storeFiles: files => ipcRenderer.invoke('dock', 'shelf-drop', files.map(f => webUtils.getPathForFile(f))),
  dragFiles: paths => ipcRenderer.invoke('shelf-drag', paths),
  recycle: files => ipcRenderer.invoke('dock', 'recycle', files.map(f => webUtils.getPathForFile(f))),
  drop: files => ipcRenderer.invoke('dock', 'drop', files.map(f => webUtils.getPathForFile(f))),
})
