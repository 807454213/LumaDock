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
