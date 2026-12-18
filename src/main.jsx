import { useState, useEffect } from 'react'
import { mergeState } from './state.mjs'
import { createRoot } from 'react-dom/client'
import { playVolumeFeedback, cancelVolumeFeedback } from './volume-feedback'
import { IconPack } from './icons/IconPack'
import './base.css'

const { call, listen } = window.dock
const kind = location.hash.slice(1)
if (kind === 'finder') window.dock.onVolumeFeedback(playVolumeFeedback)

// Each window has its own renderer. Load only the view it will actually show.
function loadView() {
  if (kind === 'finder') return import('./Finder')
  if (kind === 'quick') return import('./QuickPanel')
  if (kind.startsWith('settings')) return import('./Settings')
  return import('./Dock')
}

function App({ View }) {
  const [data, setData] = useState()
  useEffect(() => {
    listen(patch => setData(previous => mergeState(previous, patch, kind)))
    call('ready')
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
  if (!data || (kind === 'quick' && !data.quickOpen)) return null
  return (
    <IconPack.Provider value={data.prefs.devicePack || 'original'}>
      <View {...data} call={call} />
    </IconPack.Provider>
  )
}

loadView().then(({ default: View }) => {
  createRoot(document.getElementById('root')).render(<App View={View} />)
})
