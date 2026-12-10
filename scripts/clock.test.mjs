import test from 'node:test'
import assert from 'node:assert/strict'
import {formatDate,formatClock} from '../src/clock.mjs'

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
