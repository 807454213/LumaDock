// Run with one or more checks/{electron,desktop}-{glass,transparent}-* directories.
// Each time point is summed before taking medians, so a short-lived helper
// cannot make the tree appear to have a higher steady-state footprint.
import { readFileSync } from 'node:fs'
import { basename, join, resolve } from 'node:path'
import { pathToFileURL } from 'node:url'

const mib = 1024 * 1024
const sort = a => [...a].sort((a, b) => a - b)
export function median(a) {
  const v = sort(a)
  if (!v.length || v.some(n => !Number.isFinite(n))) throw Error('Missing or invalid measurements')
  return (v[(v.length - 1) >> 1] + v[v.length >> 1]) / 2
}
const indexBy = (rows, key) => Object.groupBy(rows, key)
const pair = (rows, op) => ['pws', 'bytes'].map(k => op(rows.map(s => s[k])))
const sum = a => a.reduce((x, y) => x + y, 0)
const bounds = a => [Math.min(...a), median(a), Math.max(...a)]
const phases = ['idle', 'calendar', 'closed30']
const read = file => readFileSync(file, 'utf8').replace(/^\uFEFF/, '').trim()

export function summarize(csv, timing, name) {
  if (timing.error) throw Error(timing.error)
  if (timing.samples?.length !== 6 || timing.samples.some(x => !(x.painted >= x.shown && x.shown > 0))) {
    throw Error('Expected six completed calendar clicks in ' + name)
  }
  const [header, ...data] = csv.trim().split(/\r?\n/)
  if (header !== 'sample,phase,id,parent,name,pws,bytes') throw Error('Unexpected benchmark CSV header')
  const rows = data.map(line => {
    const [sample, phase, pid, , image, resident, commit] = line.split(',')
    if (!pid || !image || !(commit > 0) || !(resident >= 0)) throw Error('Invalid sample in ' + name)
    return { sample, phase, pid, image, pws: +resident / mib, bytes: +commit / mib }
  })
  const result = {}
  for (const phase of phases) {
    const points = Object.values(indexBy(rows.filter(r => r.phase === phase), r => r.sample))
    if (points.length < 5) throw Error('Not enough samples for ' + phase + ' in ' + name)
    const images = [...new Set(points.flatMap(p => p.map(r => r.image)))]
    function series(image) {
      const totals = points.map(p => pair(image ? p.filter(r => r.image === image) : p, sum))
      return [0, 1].map(i => totals.map(v => v[i]))
    }
    const tree = series()
    result[phase] = {
      count: points.length, tree: tree.map(median), peak: tree.map(v => Math.max(...v)),
      byImage: Object.fromEntries(images.map(i => [i, series(i).map(median)])),
      processes: Object.entries(indexBy(points.flat(), r => r.pid)).map(([pid, list]) => ({
        pid, name: list[0].image, samples: list.length, activeMedian: pair(list, median),
      })),
    }
  }
  return { name, width: timing.width, ...result,
    first: timing.samples[0].painted, warm: median(timing.samples.slice(1).map(x => x.painted)),
    clicks: timing.samples.map(x => x.painted),
  }
}

export function compare(runs) {
  const result = {}
  for (const [group, entries] of Object.entries(indexBy(runs, r => r.name.split('-').slice(0, 2).join('-')))) {
    const stats = {}
    for (const phase of phases) {
      const metrics = f => [0, 1].map(i => median(entries.map(e => f(e[phase])[i])))
      const images = [...new Set(entries.flatMap(e => Object.keys(e[phase].byImage)))]
      stats[phase] = {
        tree: metrics(p => p.tree),
        peak: metrics(p => p.peak),
        byImage: Object.fromEntries(images.map(image => [image, metrics(p => p.byImage[image] ?? [0, 0])])),
      }
    }
    result[group] = { n: entries.length, widths: [...new Set(entries.map(e => e.width))],
      ...stats, first: bounds(entries.map(r => r.first)), warm: bounds(entries.map(r => r.warm)),
    }
  }
  return result
}

if (process.argv[1] && pathToFileURL(resolve(process.argv[1])).href === import.meta.url) {
  const runs = process.argv.slice(2).map(dir => summarize(read(join(dir, 'samples.csv')),
    JSON.parse(read(join(dir, 'timing.json'))), basename(dir)))
  if (!runs.length) throw Error('Pass the benchmark directories printed by measure-desktop.ps1')
  console.log(JSON.stringify({ comparison: compare(runs), runs },
    (_, v) => typeof v === 'number' ? +v.toFixed(2) : v, 2))
}
