const assert=require('node:assert/strict')
const { mock }=require('node:test')
const {create,shouldWatchBrightness}=require('../hardware.cjs')
const wait=ms=>new Promise(resolve=>setTimeout(resolve,ms))
const sent=[]
let input='mic1',output='a'
const factory=file=>({stop(){},ask:async line=>{
 const req=JSON.parse(line)
 sent.push(req)
 await wait(8)
 if(file.endsWith('Audio.exe')){
   if(req.action==='select')output=req.id
   if(req.action==='select-input'&&req.id!=='unresponsive')input=req.id
   return {
     items:['a','b'].map(id=>({id,active:id===output})),
     inputs:['mic1','mic2','unresponsive'].map(id=>({id,active:id===input})),
   }
 }
 if(file.endsWith('PowerMode.exe'))return {mode:'最佳性能',scheme:'平衡'}
 return {items:['external','internal'].map((id,i)=>({id,writable:true,primary:!i,value:id===req.id?req.value:35}))}
}})
async function testInputPage(){
 const requests=[],levels=[]
 const api=create({notify(){},onInputLevel:(id,value)=>levels.push([id,value]),factory:()=>({stop(){},async ask(line){
   if(line==='peak'||line==='stop-peak'){
     requests.push(line)
     return line==='peak'?42:true
   }
   requests.push(JSON.parse(line))
   await new Promise(resolve=>setImmediate(resolve))
   return {items:[],inputs:[{id:'mic',active:true}]}
 }})})
 const flush=async()=>{for(let i=0;i<3;i++)await new Promise(resolve=>setImmediate(resolve))}
 try{
   api.open('volume')
   api.open('volume','input') // switch before the first output read returns
   await flush()
   assert.deepEqual(requests,[{action:'list'},{action:'list',page:'input'}])
   assert.equal(api.watchInput('other'),false)
   assert.equal(api.watchInput('mic'),true)
   assert.equal(api.watchInput('mic'),true)
   await flush()
   assert.deepEqual(levels,[['mic',42]])
   assert.equal(requests.filter(r=>r==='peak').length,1)
   api.run({mode:'volume',action:'select-input',id:'mic'})
   await flush()
   assert.deepEqual(requests.at(-1),{action:'select-input',id:'mic',page:'input'})
   api.open('volume','output')
   await flush()
   assert.equal(requests.at(-2),'stop-peak')
   assert.equal(api.watchInput('mic'),false)
   assert.deepEqual(requests.at(-1),{action:'list'})
   api.open('volume','input')
   await flush()
   assert.ok(api.watchInput('mic'))
   api.open(null)
   await flush()
   assert.deepEqual(levels,[['mic',42]])
   assert.equal(requests.at(-1),'stop-peak')
   assert.equal(api.watchInput('mic'),false)
   api.run({mode:'volume',page:'input'})
   await flush()
   assert.deepEqual(requests.at(-1),{action:'list'})
 }finally{api.stop()}
}
async function testPeakTimeout(){
 const levels=[]
 let stopped=0,peak=60
 const api=create({notify(){},onInputLevel:(_,value)=>levels.push(value),factory:()=>({stop(){},async ask(line){
   if(line==='peak')return peak
   if(line==='stop-peak'){stopped++;return true}
   return {items:[],inputs:[{id:'mic',active:true}]}
 }})})
 const flush=()=>new Promise(resolve=>setImmediate(resolve))
 mock.timers.enable({apis:['setInterval','setTimeout']})
 try{
   api.open('volume','input')
   await flush()
   assert.ok(api.watchInput('mic'))
   await flush()
   mock.timers.tick(50);await flush()
   assert.deepEqual(levels,[60])
   peak=0
   for(let i=0;i<15;i++){mock.timers.tick(50);await flush()}
   assert.equal(levels.at(-1),0)
   peak=87
   mock.timers.tick(50);await flush()
   assert.equal(levels.at(-1),87)
   mock.timers.tick(1500);await flush()
   assert.equal(stopped,1)
   const count=levels.length
   peak=20
   mock.timers.tick(500);await flush()
   assert.equal(levels.length,count)
 }finally{api.stop();mock.timers.reset()}
}
async function testWheel(){
 const prefs={top:true,barLayout:{hidden:[]},centerClock:true,clockStatus:false,brightnessPercent:false}
 assert.equal(shouldWatchBrightness(prefs,false),false)
 prefs.clockStatus=true
 assert.equal(shouldWatchBrightness(prefs,false),true)
 prefs.centerClock=false
 assert.equal(shouldWatchBrightness(prefs,false),false)
 prefs.brightnessPercent=true
 assert.equal(shouldWatchBrightness(prefs,false),true)
 assert.equal(shouldWatchBrightness(prefs,true),false)
 prefs.barLayout.hidden=['brightness','calendar']
 assert.equal(shouldWatchBrightness(prefs,false),false)
 let actual=30,watch=true,idleMs,releases=0
 const calls=[]
 const api=create({
   watchBrightness:()=>watch,
   notify(){},
   factory(_file,_args,options){
     idleMs=options.idleMs
     return {stop(){},release(){releases++},async ask(line){
       const req=JSON.parse(line)
       calls.push(req)
       await new Promise(resolve=>setImmediate(resolve))
       if(req.action==='adjust')actual=Math.max(0,Math.min(100,actual+req.delta))
       if(req.action==='set')actual=req.value
       return {items:[{id:'primary',primary:true,writable:true,value:actual}]}
     }}
   },
 })
 const wheel=delta=>api.run({mode:'brightness',action:'adjust',delta})
 const flush=async()=>{for(let i=0;i<4;i++)await new Promise(resolve=>setImmediate(resolve))}
 mock.timers.enable({apis:['setInterval']})
 try{
   api.start()
   await flush()
   assert.equal(api.primary().value,30)
   for(const invalid of [undefined,0,'2',1.5,101,-101])assert.equal(wheel(invalid),false)
   actual=80 // A hardware key changed the display while the toolbar still shows 30%.
   assert.ok(wheel(2))
   await flush()
   assert.equal(api.primary().value,82)
   assert.deepEqual(calls[1],{action:'adjust',delta:2})
   for(const delta of [-2,-2,-2,-2,2])assert.ok(wheel(delta))
   await flush()
   assert.deepEqual(calls.slice(2).map(r=>r.delta),[-2,-4])
   assert.equal(api.primary().value,76)
   wheel(2);wheel(2);wheel(-2)
   await flush()
   assert.equal(calls.length,5)
   wheel(-2);wheel(-2)
   api.run({mode:'brightness',action:'set',id:'primary',value:50})
   await flush()
   assert.deepEqual(calls.slice(5).map(r=>r.action),['adjust','set'])
   assert.equal(api.primary().value,50)
   assert.ok(idleMs>0&&idleMs<16000)
   actual=65
   watch=false;mock.timers.tick(180000);await flush()
   assert.equal(calls.length,7)
   watch=true;mock.timers.tick(89999);await flush()
   assert.equal(calls.length,7)
   mock.timers.tick(1);await flush()
   assert.equal(api.primary().value,65)
   assert.equal(calls.length,8)
   assert.equal(releases,2)
   api.open('controls');await flush()
   mock.timers.tick(4800);await flush()
   assert.equal(calls.length,10)
   api.open('brightness');await flush()
   assert.equal(calls.length,11)
   assert.equal(releases,2)
   api.stop();mock.timers.tick(180000);await flush()
   assert.equal(calls.length,11)
 }finally{api.stop();mock.timers.reset()}
}
async function test(){
 await testInputPage()
 await testPeakTimeout()
 await testWheel()
 const api=create({factory,notify(){}})
 for(const mode of ['brightness','volume','battery'])api.open(mode)
 api.open(null)
 await wait(50)
 assert.equal(api.primary().id,'external')
 assert.equal(api.state.battery.mode,'最佳性能')
 assert.equal(api.run({mode:'volume',action:'select',id:'gone'}),false)
 assert.equal(api.run({mode:'volume',action:'select',id:'mic2'}),false)
 assert.equal(api.run({mode:'volume',action:'select-input',id:'b'}),false)
 assert.equal(api.run({mode:'volume',action:'select-input',id:'gone'}),false)
 assert.ok(api.run({mode:'volume',action:'select-input',id:'mic2'}))
 await wait(25)
 assert.equal(api.state.volume.inputs.find(i=>i.active).id,'mic2')
 assert.equal(api.state.volume.items.find(i=>i.active).id,'a')
 assert.equal(api.state.volume.inputError,undefined)
 assert.ok(api.run({mode:'volume',action:'select-input',id:'unresponsive'}))
 await wait(25)
 assert.match(api.state.volume.inputError,/输入/)
 assert.equal(api.state.volume.error,undefined)
 assert.ok(api.run({mode:'volume',action:'select',id:'b'}))
 for(let value=30;value<=60;value++)api.run({mode:'brightness',action:'set',id:'external',value})
 await wait(70)
 assert.equal(api.state.volume.items.find(i=>i.active).id,'b')
 assert.equal(api.state.volume.inputs.find(i=>i.active).id,'mic2')
 assert.equal(api.primary().value,60)
 assert.deepEqual(sent.filter(i=>i.action==='set').map(i=>i.value),[30,60])
 api.stop()
 const safe=create({factory,readonly:true,notify(){}})
 safe.run({mode:'volume'});await wait(25)
 safe.open('volume','input');await wait(25)
 assert.equal(safe.watchInput('mic2'),false)
 assert.equal(safe.run({mode:'volume',action:'select',id:'b'}),false)
 assert.equal(safe.run({mode:'volume',action:'select-input',id:'mic2'}),false)
 assert.equal(safe.run({mode:'brightness',action:'adjust',delta:2}),false)
 safe.stop()
 console.log('Audio routing, stale IDs, display targeting, write coalescing, power state and smoke guards passed.')
}
async function mixerTest(){
 const sent=[]
 let muted=false
 const mixer=create({notify(){},factory:()=>({stop(){},async ask(line){
   const req=JSON.parse(line)
   sent.push(req)
   await wait(6)
   if(req.page==='mixer')return {sessions:[{id:'fixture',name:'测试音源',value:40,muted:false}]}
   if(req.action==='mute-input')muted=req.value
   return {items:[{id:'spk',active:true}],inputs:[{id:'mic',active:true,muted}]}
 }})})
 try{
   mixer.open('volume','input')
   await wait(35)
   const write=(action,id,value)=>mixer.run({mode:'volume',action,id,value})
   assert.equal(write('mute-input','stale',true),false)
   assert.equal(write('mute-input','mic',1),false)
   assert.ok(write('mute-input','mic',true))
   await wait(25)
   assert.equal(mixer.state.volume.inputs[0].muted,true)
   assert.equal(mixer.watchInput('mic'),false)
   assert.ok(write('mute-input','mic',false))
   await wait(25)
   assert.equal(mixer.state.volume.inputs[0].muted,false)
   mixer.open('volume','mixer')
   await wait(25)
   assert.equal(write('mute-input','mic',true),false)
   assert.equal(write('app-volume','stale',33),false)
   assert.equal(write('app-mute','fixture','yes'),false)
   assert.equal(write('app-volume','fixture',NaN),false)
   for(let value=10;value<=105;value++)assert.ok(write('app-volume','fixture',value))
   assert.ok(write('app-mute','fixture',true))
   await wait(55)
   assert.deepEqual(sent.filter(r=>r.action==='app-volume').map(r=>r.value),[10,100])
   assert.deepEqual(sent.at(-1),{action:'app-mute',id:'fixture',page:'mixer',value:true})
   assert.equal(mixer.state.volume.items[0].id,'spk')
   mixer.run({mode:'volume'})
   mixer.open(null)
   await wait(30)
   assert.equal(mixer.state.volume.sessions,undefined)
   assert.equal(write('app-volume','fixture',50),false)
   console.log('Per-app routing, mic mute, coalescing, panel teardown and stale results passed.')
 }finally{mixer.stop()}
}
test().then(mixerTest).catch(e=>{console.error(e);process.exitCode=1})
