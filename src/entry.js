import './base.css'

// The shared popup can paint the calendar and music details without starting a second React app.
if (location.hash === '#quick' && location.search === '?warm=1') import('./warm-panel')
else import('./main.jsx')
