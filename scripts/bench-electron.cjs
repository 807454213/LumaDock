// Launch via scripts/measure-desktop.ps1 in the isolated smoke-test profile.
// Substitute only the smoke driver. The shell, IPC and UI all run unmodified.
const fs = require('node:fs')
const path = require('node:path')
const { setTimeout: delay } = require('node:timers/promises')

if (!process.argv.includes('--smoke-test') || !process.env.LUMA_BENCH_DIR) throw Error('Use the desktop harness')
const root = process.env.LUMA_BENCH_DIR
const phase = name => fs.writeFileSync(path.join(root, 'phase'), name)
const output = value => fs.writeFileSync(path.join(root, 'timing.json'), JSON.stringify(value, null, 2))
const smoke = require.resolve('../smoke.cjs')

// Mirror desktop/src/app/checks.rs::lifecycle. Wait for the right document
// and the native opacity mask, not just for the IPC command to return.
async function lifecycle(run, getQuick, extended) {
  const panels = [
    ['calendar', '.calendar-panel'], ['controls', 'main.cc'], ['shelf', '.file-shelf'],
    ['folders', '.folder-panel'], ['menu', '.power-grid'], ['calendar', '.calendar-panel'],
  ]
  const all = [...new Set(panels.map(([, s]) => s))].join(',')
  const result = { switches: 0, retired: 0, parked: [] }
  function parked() {
    const w = getQuick()
    if (!w || w.isDestroyed() || w.isVisible()) throw Error('Expected the original hidden quick window')
    const size = w.getContentSize()
    // Electron may clamp the 1x1 request. Match v0.17.5 smoke.cjs.
    if (size.some(n => n >= 180)) throw Error('Panel still large after parking: ' + size)
    result.parked.push(size)
  }
  phase('prepare')
  await delay(14000)
  parked()
  phase('idle')
  await delay(7000)
  for (let batch = 1; batch <= (extended ? 4 : 2); batch++) {
    phase('switch' + batch)
    const w = getQuick()
    let reloaded = false
    w.webContents.once('did-finish-load', () => { reloaded = true })
    for (let i = 0; i < 12; i++) {
      for (const [key, selector] of panels) {
        await run("document.querySelector('[data-action=" + key + "]').click()")
        const deadline = performance.now() + 5000
        for (;;) {
          if (w.isVisible() && w.getOpacity() >= 0.95 &&
            await w.webContents.executeJavaScript("!!document.querySelector('" + selector + "') && document.querySelectorAll('" + all + "').length===1")) break
          if (performance.now() >= deadline) throw Error('Missing unmasked ' + key + ' in round ' + i)
          await delay(5)
        }
        result.switches++
      }
      await w.webContents.executeJavaScript("window.dock.call('dismiss')")
      await delay(80)
      if (w.isVisible()) throw Error('Panel still visible after dismiss')
    }
    phase('cooldown')
    await delay(30500)
    parked()
    if (!reloaded || await getQuick().webContents.executeJavaScript("!document.hidden || !!document.querySelector('#root > *,canvas,.calendar-panel')"))
      throw Error('Expected the original 25 second idle reload')
    result.retired++
    phase('after' + batch * 12)
    await delay(7000)
  }
  if (extended) {
    phase('cooldown')
    await delay(82500)
    parked()
    phase('idle120')
    await delay(8500)
  }
  return result
}

require.cache[smoke] = { loaded: true, exports: async ({ app, getQuick, getTopbar, change }) => {
  try {
    const bar = getTopbar()
    const run = s => bar.webContents.executeJavaScript(s)
    const clear = process.env.LUMA_FLAT === '1'
    change({ showRunning: false, islandMusic: process.env.LUMA_MUSIC === '1', centerClock: true, clockStatus: true,
      ...(clear ? { barOpacity: 0, dockOpacity: 0 } : {}) })
    const stress = process.argv.includes('--stress-panels')
    const extended = process.argv.includes('--long-idle')
    const info = { width: bar.getBounds().width, displays: require('electron').screen.getAllDisplays().map(d => String(d.id)) }
    if (stress) {
      info.lifecycle = await lifecycle(run, getQuick, extended)
      if (!extended) return output(info)
    } else {
      phase('boot')
      await delay(14000)
      phase('idle')
      await delay(10000)
    }
    phase('click')
    const samples = []
    for (let i = 0; i < 6; i++) {
      const win = getQuick()
      if (!win) throw Error('Missing quick window')
      const started = performance.now()
      const visible = new Promise(resolve => win.once('show', () => resolve(performance.now() - started)))
      await run("document.querySelector('[data-action=calendar]').click()")
      const shown = await Promise.race([visible, delay(2000, -1)])
      const until = started + 2500
      while ((!win.isVisible() || win.getOpacity() < 0.95) && performance.now() < until) await delay(2)
      const painted = performance.now() - started
      if (shown < 0 || painted >= 2500) throw Error('Timed out waiting for calendar frame')
      samples.push({ shown, painted })
      if (i < 5) {
        await delay(125)
        await win.webContents.executeJavaScript("window.dock.call('dismiss')")
        await delay(430)
      }
    }
    if (stress) {
      await getQuick().webContents.executeJavaScript("window.dock.call('dismiss')")
      return output({ ...info, samples })
    }
    await delay(1800)
    phase('calendar')
    await delay(7000)
    await getQuick().webContents.executeJavaScript("window.dock.call('dismiss')")
    phase('cooldown')
    await delay(30000)
    phase('closed30')
    await delay(8000)
    output({ ...info, samples })
  } catch (error) {
    output({ error: error.stack })
  } finally {
    app.quit()
  }
} }
require('../main.cjs')
