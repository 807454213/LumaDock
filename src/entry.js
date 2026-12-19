import './base.css'

import { connectDesktop } from './desktop-bridge.mjs'

const desktop = !window.dock && !!window.chrome?.webview
if (desktop) {
  document.documentElement.dataset.compositor = 'webview2'
  connectDesktop(window)
}

// The shared popup can paint the calendar and music details without starting a second React app.
if (desktop && location.hash === '#quick') {
  // One environment for all controllers. The lightweight island renderer is
  // local to this controller and is ready before the first IPC round trip.
  import('./IslandPanel').then(async ({ mountIsland }) => {
    await import('./warm-panel')
    window.attachIsland?.(mountIsland)
  })
} else if (location.hash === '#quick' && location.search === '?warm=1') import('./warm-panel')
else import('./main.jsx')
