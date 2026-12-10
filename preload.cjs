const { contextBridge, ipcRenderer, webUtils } = require('electron')

contextBridge.exposeInMainWorld('dock', {
  call: (...args) => ipcRenderer.invoke('dock', ...args),
  listen: fn => ipcRenderer.on('state', (_, data) => fn(data)),
  drop: files => ipcRenderer.invoke('dock', 'drop', files.map(f => webUtils.getPathForFile(f))),
})
