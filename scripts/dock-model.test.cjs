const { test } = require('node:test')
const assert = require('node:assert/strict')
const { editPins, normalize, dockItems, mergePaths, migrateBar, SHELF_LIMIT, dragPaths } = require('../dock-model.cjs')
const { create } = require('../utilities.cjs')
const initial = ['A', 'B', 'C', 'D'].map(path => ({ path, name: path, args: ['--profile', path], wins: [path] }))
const form = pins => editPins(pins, { action: 'combine', target: 'B', source: 'A' })

test('combine, move, rename and split preserve shortcuts, running windows and arguments', () => {
  let pins = form(initial)
  const target = pins[0].groupId
  assert.deepEqual(dockItems(pins)[0].wins, ['B','A'])
  pins = editPins(pins, { action: 'combine', target, source: 'C' })
  pins = editPins(pins, { action: 'move', source: target, target: 'D' })
  pins = editPins(pins, { action: 'rename', target, name: '  设计  ' })
  pins = normalize(JSON.parse(JSON.stringify(pins)))
  assert.equal(dockItems(pins)[1].name, '设计')
  assert.equal(dockItems(pins)[1].members.length, 3)
  assert.equal(editPins(pins, { action: 'combine', source: target, target: 'D' }), pins)
  assert.equal(editPins(pins, { action: 'combine', source: 'D', target: 'D' }), pins)
  pins = editPins(pins, { action: 'extract', source: 'B', target })
  assert.deepEqual(pins.at(-1), initial[1])
  assert.deepEqual(normalize(pins.filter(p => p.path !== 'C')), [initial[3], initial[0], initial[1]])
  assert.deepEqual(editPins(pins, { action: 'dissolve', target }), [initial[3], initial[0], initial[2], initial[1]])
})

test('shelf merges only distinct path references, including network files', () => {
  assert.deepEqual(mergePaths(['C:\\Demo\\File.txt'], ['C:/demo/./FILE.txt','relative',null,'bad\0file','\\\\host\\share\\dir']),
    ['C:\\Demo\\File.txt', '\\\\host\\share\\dir'])
})

test('favorites deduplicate normalized Windows paths without inheriting the shelf limit', () => {
  const existing = ['D:\\常用\\文档']
  const paths = mergePaths(existing, ['d:/常用/文档/', 'D:/图片', 'D:/图片/../图片'])
  assert.deepEqual(paths, [...existing, 'D:\\图片'])
  assert.deepEqual(mergePaths(paths, ['D:/图片']), paths)
  assert.equal(mergePaths([], Array.from({length: 210}, (_, i) => 'D:/folder/' + i)).length, 210)
})

test('shelf bounds unique entries and stops processing a large drag at the limit', () => {
  assert.equal(SHELF_LIMIT, 200)
  function *many() {
    yield 'D:/KEEP'
    yield 'relative'
    for (let i=1;i<200;i++) yield 'D:/file-' + i
    throw Error('continued past the limit')
  }
  const paths = mergePaths(['D:\\keep'], many(), SHELF_LIMIT)
  assert.equal(paths.length, 200)
  assert.equal(paths[0], 'D:\\keep')
  assert.equal(paths.at(-1), 'D:\\file-199')
  assert.deepEqual(mergePaths(paths, ['D:/next'], SHELF_LIMIT), paths)
})

test('shelf export verifies only requested members and skips missing or inaccessible references', async () => {
  const checked=[]
  const check = async value => {
    checked.push(value)
    if (value === 'missing') throw Error('not found')
  }
  const shelf=['A','missing','B','untouched']
  assert.deepEqual(await dragPaths(shelf,['B','missing','A','A','outside'],check),['A','B'])
  assert.deepEqual(checked,['A','missing','B'])
  assert.deepEqual(await dragPaths(shelf,['missing'],check),[])
})

test('old custom layout keeps hidden, side and free positions', () => {
  const layout = {left:['settings'],right:['folders','desktop'],hidden:['desktop'],positions:{desktop:.7}}
  migrateBar(layout)
  migrateBar(layout)
  assert.deepEqual(layout, {left:['settings'],right:['folders','shelf','desktop','media'],hidden:['desktop','media'],positions:{desktop:.7}})
})

function mock(confirm) {
  const actions = [], alarms = new Map()
  const control = create({
    confirm: async () => confirm, notify() {}, intercept: name => {actions.push(name); return true},
    now: () => 300, schedule: (fn, ms) => {alarms.set(fn, ms);return fn}, cancel: fn => alarms.delete(fn),
    error: assert.fail, run: assert.fail, shell: {trashItem:assert.fail}, host: {request:assert.fail},
  })
  return { actions, control, alarms }
}

test('destructive operations and schedule always require confirmation', async () => {
  const {actions,control,alarms} = mock(false)
  for (const action of ['restart','shutdown','schedule','bad']) assert.equal(await control.power({action,minutes:1}), false)
  await control.trash('empty')
  await control.trash('drop',['C:/temp/demo'])
  assert.deepEqual(actions, [])
  assert.equal(alarms.size, 0)
})

test('one cancellable timer, valid minutes, no shutdown on exit', async () => {
  const {actions, control, alarms} = mock(true)
  const schedule = minutes => control.power({action:'schedule',minutes})
  for(const n of [-5,0,1.5,'60',1441]) assert.equal(await schedule(n),false)
  await schedule(15)
  await schedule(30)
  assert.deepEqual([...alarms.values()],[1800000])
  assert.equal(control.deadline, 1800300)
  await control.power({ action:'cancel' })
  assert.equal(alarms.size,0)
  await schedule(1)
  control.stop()
  assert.equal(alarms.size,0)
  assert.deepEqual(actions,[])
  await schedule(1)
  await [...alarms.keys()][0]()
  assert.deepEqual(actions,['power:shutdown'])
  assert.equal(control.deadline,0)
})

test('sleep past the deadline cancels shutdown, early wake re-arms only remaining time', async () => {
  let now = 0, delay = 0, alerted = false
  const control = create({
    now: () => now, intercept: assert.fail, error: () => { alerted = true },
    schedule: (fn, ms) => { delay = ms; return fn }, cancel: () => { delay = 0 },
    notify() {}, confirm: async () => true,
  })
  await control.power({ action:'schedule', minutes:1 })
  now = 28000
  control.resume()
  assert.equal(delay, 32000)
  now = 80000
  control.resume()
  assert.equal(control.deadline, 0)
  assert.equal(delay, 0)
  assert.ok(alerted)
})

test('recycle is guarded against volume roots and unknown commands', async () => {
  const {actions,control} = mock(true)
  await control.trash('drop',['C:/'])
  await control.trash('drop',['relative'])
  await control.trash('other')
  assert.deepEqual(actions,[])
  await control.trash('drop',['C:/test'])
  assert.deepEqual(actions,['trash:drop'])
})
