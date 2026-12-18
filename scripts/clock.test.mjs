import test from 'node:test'
import assert from 'node:assert/strict'
import {formatDate,formatClock} from '../src/clock.mjs'
import {clockChange, rememberClock} from '../src/clock-status.mjs'

test('Chinese, numeric and hidden dates use the local calendar',()=>{
  const day=new Date(2026,1,3,0,5,9)
  assert.deepEqual(['short','long','iso','slash','md','none'].map(f=>formatDate(day,f)),
    ['2月3日','2026年2月3日','2026-02-03','2026/02/03','02/03',''])
  assert.deepEqual(formatClock(day),{date:'2月3日 周二',time:'00:05'})
  assert.equal(formatClock(day,{dateFormat:'none'}).date,'周二')
  assert.equal(formatClock(day,{dateFormat:'none',showWeekday:false}).date,'')
  assert.equal(formatClock(day,{dateFormat:'iso',showWeekday:false}).date,'2026-02-03')
})
test('AM, noon, PM, seconds and local day rollover',()=>{
  const at=(h,m=5,s=9)=>new Date(2026,11,31,h,m,s)
  const style={timeFormat:'12',showSeconds:true}
  assert.equal(formatClock(at(0),style).time,'上午 12:05:09')
  assert.equal(formatClock(at(12),style).time,'下午 12:05:09')
  assert.equal(formatClock(at(13),style).time,'下午 1:05:09')
  assert.equal(formatClock(at(23,59,59),{showSeconds:true}).time,'23:59:59')
  assert.deepEqual(formatClock(at(24,0,0),{dateFormat:'iso'}),{date:'2027-01-01 周五',time:'00:00'})
})

const idle={volume:42,muted:false,brightness:30,charging:true,shelfCount:2,playing:true,title:'曲目一',artist:'音乐家'}
const update=patch=>clockChange(idle,{...idle,...patch})
test('status clock ignores initialization, disconnected sensors, timeline ticks and removals',()=>{
  assert.equal(clockChange(null,idle),null)
  assert.equal(clockChange({},idle),null)
  assert.equal(update({volume:null,brightness:null,charging:undefined}),null)
  assert.equal(update({shelfCount:1,position:400,playing:false}),null)
  assert.equal(update({title:'曲目二',playing:false}),null)
  assert.equal(update({title:''}),null)
})
test('status clock represents zero levels, changes, mute and connected devices',()=>{
  assert.deepEqual(update({volume:0}),{kind:'volume',text:'音量',level:0})
  assert.deepEqual(update({brightness:0}),{kind:'brightness',text:'亮度',level:0})
  assert.equal(update({muted:true,volume:0}).kind,'mute')
  assert.equal(clockChange({...idle,muted:true},idle).level,42)
  assert.equal(update({charging:false}).kind,'battery')
  assert.equal(update({shelfCount:5}).text,'已暂存 3 项')
  assert.deepEqual(update({title:'曲目二'}),{kind:'music',text:'曲目二 · 音乐家'})
})

test('track gaps preserve the last title and artist without replaying an unchanged song',()=>{
  let previous
  const step=patch=>{
    const next={...idle,...patch}
    const change=clockChange(previous,next)
    previous=rememberClock(previous,next)
    return change
  }
  assert.equal(step({title:''}),null)
  assert.equal(step({}),null)
  assert.equal(step({title:'',artist:'',playing:false}),null)
  assert.equal(step({title:'  ',artist:''}),null)
  assert.equal(step({}),null)
  assert.equal(step({title:'',artist:'',brightness:75}).kind,'brightness')
  assert.equal(step({title:undefined,artist:undefined,brightness:75}),null)
  assert.deepEqual(step({title:'曲目二',brightness:75}),{kind:'music',text:'曲目二 · 音乐家'})
  assert.equal(step({title:'曲目二',brightness:75}),null)
})
