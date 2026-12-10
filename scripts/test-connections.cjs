const assert=require('node:assert/strict')
const {create}=require('../connections.cjs')
const requests=[]
const fake=exe=>({ask:async raw=>{
 const req=JSON.parse(raw);requests.push(req)
 return {items:exe.endsWith('Wifi.exe')?[
  {id:'guest',name:'Guest',saved:false,connected:false,needsPassword:true,signal:91},
  {id:'home',name:'Home',saved:true,connected:true,signal:55},
 ]:[
  {id:'nearby',name:'Nearby',paired:false,connected:false,canPair:true},
  {id:'speaker',name:'Speaker',paired:true,connected:false,canConnect:true},
  {id:'input',name:'Keyboard',paired:true,connected:true,canDisconnect:false}
 ]}
},stop(){}})
async function testIdleBlePairing(){
 let now=0, present=true, cached=false
 const commands=[]
 const nearby={id:'ble:123',name:'Nearby',paired:false,canPair:true}
 const factory=(_exe,_args,{idleMs})=>{
  assert.equal(idleMs,45000)
  return {stop(){},async ask(raw){
   const req=JSON.parse(raw)
   commands.push(req.action)
   if(req.action==='scan')cached=present
   if(req.action==='pair'&&(!cached||req.id!==nearby.id))return {items:[],error:'not-found'}
   return {items:cached?[nearby]:[]}
  }}
 }
 const api=create({factory,now:()=>now})
 const run=action=>api.run({mode:'bluetooth',action,id:nearby.id})
 await run('scan')
 now=1000
 assert.equal((await run('pair')).error,null)
 assert.deepEqual(commands,['scan','pair'])
 now+=46000
 cached=false
 assert.equal((await run('pair')).error,null)
 assert.deepEqual(commands,['scan','pair','scan','pair'])
 now+=46000
 cached=false
 present=false
 assert.ok((await run('pair')).error)
 assert.deepEqual(commands,['scan','pair','scan','pair','scan'])
 api.stop()
}
async function run(){
 await testIdleBlePairing()
 const api=create({factory:fake})
 const wifi=req=>api.run({mode:'wifi',...req})
 const bt=req=>api.run({mode:'bluetooth',...req})
 assert.ok((await wifi({action:'connect',id:'home'})).error)
 assert.deepEqual((await wifi({action:'list'})).items.map(i=>i.id),['home','guest'])
 await wifi({action:'connect',id:'guest',password:'demo-only'})
 assert.deepEqual(requests.at(-1),{action:'connect',id:'guest',password:'demo-only'})
 assert.deepEqual((await bt({action:'scan'})).items.map(i=>i.id),['input','speaker','nearby'])
 const count=requests.length
 assert.ok((await bt({action:'disconnect',id:'input'})).error)
 assert.equal(requests.length,count)
 await bt({action:'connect',id:'speaker'})
 assert.deepEqual(requests.at(-1),{action:'connect',id:'speaker'})
 await bt({action:'pair',id:'nearby'})
 assert.deepEqual(requests.at(-1),{action:'pair',id:'nearby'})
 api.stop()
 const test=create({factory:fake,readonly:true})
 await test.run({mode:'wifi',action:'list'})
 assert.ok((await test.run({mode:'wifi',action:'disconnect',id:'home'})).error)
 test.stop()
 console.log('Connection dispatch, capabilities, ordering, and read-only checks passed')
}
run().catch(e=>{console.error(e);process.exitCode=1})
