import { useState, useEffect } from 'react'
import { mergeState, reportQuickPaint } from './state.mjs'
import { flushSync } from 'react-dom'
import { createRoot } from 'react-dom/client'
import { playVolumeFeedback, cancelVolumeFeedback } from './volume-feedback'
import { IconPack } from './icons/IconPack'

const { call, listen } = window.dock
const kind = location.hash.slice(1)
if (kind === 'finder') window.dock.onVolumeFeedback(playVolumeFeedback)
if (kind === 'dock') {
  let child
  window.dock.onWarm(async action => {
    if (action !== 'attach') {
      child = window.open('about:blank', '_blank')
      return
    }
    // The child clears its opener. Only the Dock holds the returned, local
    // window reference. Other pages and crash recovery use the standalone app.
    const panel = child
    if (!panel || panel.closed) return
    const { mountIsland } = await import('./IslandPanel')
    const url = new URL(location.href)
    url.search = '?warm=1'
    url.hash = 'quick'
    if (!panel.closed && panel.location.href === url.href) panel.attachIsland?.(mountIsland)
  })
}

// Each window loads only the view it will actually show.
function loadView() {
  if (kind === 'finder') return import('./Finder')
  if (kind === 'quick') return import('./QuickPanel')
  if (kind.startsWith('settings')) return import('./Settings')
  return import('./Dock')
}

function App({ View }) {
  const [data, setData] = useState()
  useEffect(() => {
    const unsubscribe = listen(patch => {
      const apply = () => setData(previous => mergeState(previous, patch, kind))
      // Mount and release the panel on the IPC turn, even while Chromium
      // throttles the hidden window's normal tasks.
      if (kind === 'quick' && ('quickOpen' in patch || patch.quickFrame)) {
        flushSync(apply)
        reportQuickPaint(patch, call)
      } else apply()
    })
    call('ready')
    return unsubscribe
  }, [])
  useEffect(() => {
    if (kind === 'finder' && data && (!data.prefs.volumeFeedback || data.devices.muted || !data.devices.volume)) {
      cancelVolumeFeedback()
    }
  }, [data?.prefs?.volumeFeedback, data?.devices?.muted, data?.devices?.volume])
  const dockReady = kind === 'dock' && !!data
  useEffect(() => {
    if (dockReady) call('dock-started')
  }, [dockReady])
  if (!data) return null
  if (kind === 'quick' && !data.quickOpen) return null
  return (
    <IconPack.Provider value={data.prefs.devicePack || 'original'}>
      <View {...data} call={call} />
    </IconPack.Provider>
  )
}

loadView().then(({ default: View }) => {
  createRoot(document.getElementById('root')).render(<App View={View} />)
})
