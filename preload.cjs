const { contextBridge, ipcRenderer, webUtils } = require('electron')

contextBridge.exposeInMainWorld('dock', {
  call: (...args) => ipcRenderer.invoke('dock', ...args),
  listen: fn => ipcRenderer.on('state', (_, data) => fn(data)),
  onVolumeFeedback: fn => { ipcRenderer.on('volume-feedback', (_, volume) => fn(volume)) },
  drop: files => ipcRenderer.invoke('dock', 'drop', files.map(f => webUtils.getPathForFile(f))),
})
