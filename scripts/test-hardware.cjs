const assert=require('node:assert/strict')
const {create}=require('../hardware.cjs')
const wait=ms=>new Promise(resolve=>setTimeout(resolve,ms))
const sent=[]
const factory=file=>({stop(){},ask:async line=>{
 const req=JSON.parse(line)
 sent.push(req)
 await wait(8)
 if(file.endsWith('Audio.exe'))return {items:['a','b'].map(id=>({id,active:id===(req.id||'a')}))}
 if(file.endsWith('PowerMode.exe'))return {mode:'最佳性能',scheme:'平衡'}
 return {items:['external','internal'].map((id,i)=>({id,writable:true,primary:!i,value:id===req.id?req.value:35}))}
}})
async function test(){
 const api=create({factory,notify(){}})
 for(const mode of ['brightness','volume','battery'])api.open(mode)
 await wait(50)
 assert.equal(api.primary().id,'external')
 assert.equal(api.state.battery.mode,'最佳性能')
 assert.equal(api.run({mode:'volume',action:'select',id:'gone'}),false)
 assert.ok(api.run({mode:'volume',action:'select',id:'b'}))
 for(let value=30;value<=60;value++)api.run({mode:'brightness',action:'set',id:'external',value})
 await wait(70)
 assert.equal(api.state.volume.items.find(i=>i.active).id,'b')
 assert.equal(api.primary().value,60)
 assert.deepEqual(sent.filter(i=>i.action==='set').map(i=>i.value),[30,60])
 api.stop()
 const safe=create({factory,readonly:true,notify(){}})
 safe.open('volume');await wait(25)
 assert.equal(safe.run({mode:'volume',action:'select',id:'b'}),false)
 safe.stop()
 console.log('Audio routing, stale IDs, display targeting, write coalescing, power state and smoke guards passed.')
}
test().catch(e=>{console.error(e);process.exitCode=1})
