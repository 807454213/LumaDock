import test from 'node:test'
import assert from 'node:assert/strict'
import { compare, median, summarize } from './desktop-report.mjs'

function fixture(id = 'desktop-glass-a') {
  const rows = ['sample,phase,id,parent,name,pws,bytes']
  for (const phase of ['idle', 'calendar', 'closed30']) {
    for (let i = 0; i < 6; i++) {
      rows.push([i, phase, 10, 1, 'LumaDock.exe', (i + 1) * 1048576, 15 * 1048576].join(','))
      rows.push([i, phase, 11, 10, 'Web.exe', (7 - i) * 1048576, 12 * 1048576].join(','))
      if (i === 3) rows.push([i, phase, 12, 10, 'Short.exe', 8 * 1048576, 18 * 1048576].join(','))
    }
  }
  return summarize(rows.join('\n'), { width: 1280, samples: [105, 21, 22, 25, 63, 23].map(painted => ({ shown: 2, painted })) }, id)
}

test('process-tree benchmark sums the tree at each instant and preserves short-lived peaks', () => {
  const run = fixture()
  assert.deepEqual(run.idle.tree, [8, 27])
  assert.deepEqual(run.calendar.peak, [16, 45])
  assert.deepEqual(run.closed30.byImage['Short.exe'], [0, 0])
  assert.deepEqual(run.idle.processes.find(p => p.pid === '12').activeMedian, [8, 18])
  assert.equal(run.first, 105)
  assert.equal(run.warm, 23)
})

test('benchmarks separate scenarios and retain first click outliers', () => {
  const group = compare([fixture(), { ...fixture(), first: 245 }, { ...fixture(), first: 33 }, fixture('desktop-transparentMusic-b')])
  assert.deepEqual(group['desktop-glass'].first, [33, 105, 245])
  assert.equal(group['desktop-transparentMusic'].n, 1)
  assert.equal(median([3, 4, 1, 6]), 3.5)
  assert.throws(() => median([]))
  assert.throws(() => summarize('', { samples: [] }, 'bad'))
})
