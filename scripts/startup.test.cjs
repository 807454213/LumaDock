const { test } = require('node:test')
const assert = require('node:assert/strict')
const { create } = require('../startup.cjs')
const exe = 'D:/软件/LumaDock-0.9.1/LumaDock.exe'
const old = 'D:/Old App/LumaDock.exe'
const legacy = 'electron.app.Electron'
const name = 'LumaDock.Desktop'

function fixture(entries, refuse = false) {
  const writes = []
  const app = {
    getLoginItemSettings({ path }) {
      return { launchItems: entries.filter(e=>e.path === path) }
    },
    setLoginItemSettings(options) {
      writes.push(options)
      if (refuse) return
      entries = entries.filter(e=>e.name !== options.name)
      if (options.openAtLogin) entries.push(row(options.name, options.path))
    }
  }
  const paths = Object.fromEntries(entries.map(e=>[e.name,e.path]))
  return { api: create(app, exe), paths, writes }
}
function row(name, path, enabled = true) {
  return { name, path, scope:'user', enabled, args:[] }
}
test('upgrade replaces only a verified Luma Dock entry, and only after readback',()=>{
  const { api, paths, writes } = fixture([row(legacy,old)])
  api.migrate(paths)
  assert.equal(api.enabled(),true)
  assert.deepEqual(writes.map(x=>[x.name,x.path,x.openAtLogin]),[[name,exe,true],[legacy,old,false]])
  api.set(false)
  assert.equal(api.enabled(),false)
})
test('move an enabled entry to the current path once',()=>{
  const { api, paths, writes } = fixture([row(name,old)])
  api.migrate(paths)
  api.migrate({[name]:exe})
  assert.equal(api.enabled(),true)
  assert.equal(writes.length,1)
})
test('disabled, removed, machine-wide, unrelated and custom entries are respected',()=>{
  for(const entries of [[],[row(legacy,old,false)],[row(name,old,false)],[row(legacy,'D:/Other.exe')],
    [{...row(legacy,old),scope:'machine'}],[{...row(legacy,old),args:['--custom']}]]){
    const { api, paths, writes }=fixture(entries)
    api.migrate(paths)
    assert.equal(api.enabled(),false)
    assert.equal(writes.length,0)
  }
})
test('a refused migration leaves the working legacy launch item intact',()=>{
  const { api, paths, writes } = fixture([row(legacy,old)],true)
  assert.throws(()=>api.migrate(paths))
  assert.equal(writes.length,1)
  assert.equal(writes[0].name,name)
})
