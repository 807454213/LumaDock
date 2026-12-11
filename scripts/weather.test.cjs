const {test}=require('node:test')
const assert=require('node:assert/strict')
const {create}=require('../weather.cjs')

test('weather uses the selected city day, caches the forecast and routes historical dates separately',async()=>{
 const urls=[]
 const service=create(async url=>{
   urls.push(new URL(url))
   return {ok:true,json:async()=>({daily:{time:['2026-01-02','2025-12-01'],weather_code:[3,45],temperature_2m_min:[3,0],temperature_2m_max:[9,4],precipitation_sum:[0,null]}})}
 })
 const city={name:'上海',lat:31.23,lon:121.47,zone:'Asia/Shanghai'}
 const now=new Date('2026-01-01T20:00:00Z')
 assert.equal((await service.day(city,'2026-01-02',now)).kind,'天气预报')
 assert.equal((await service.day(city,'2026-01-02',now)).min,3)
 assert.equal(urls.length,1)
 assert.equal((await service.day(city,'2025-12-01',now)).min,0)
 assert.equal(urls.at(-1).hostname,'archive-api.open-meteo.com')
 assert.match((await service.day(city,'2026-02-01',now)).message,/16/)
 assert.equal(urls.length,2)
 await assert.rejects(service.day(city,'2026-02-31',now))
})

test('seven-day details start at local today, keep missing days and reuse a cached daily forecast',async()=>{
  let reads=0
  const service=create(async()=>{
    reads++
    return {ok:true,json:async()=>({daily:{
      time:['2026-12-30','2026-12-31','2027-01-02'],
      temperature_2m_min:[1,0,-2],temperature_2m_max:[9,8,5],
      weather_code:[2,0,61],precipitation_probability_max:[20,0,85],
    }})}
  })
  const city={name:'上海',lat:31.23,lon:121.47,zone:'Asia/Shanghai'}
  const now=new Date('2026-12-30T19:00:00Z')
  await service.day(city,'2026-12-31',now)
  const days=await service.week(city,now)
  assert.equal(reads,1)
  assert.equal(days.length,7)
  assert.equal(days[0].date,'2026-12-31')
  assert.equal(days[0].weather.probability,0)
  assert.equal(days[1].weather,null)
  assert.equal(days[2].weather.min,-2)
  assert.equal(days[6].date,'2027-01-06')
})
