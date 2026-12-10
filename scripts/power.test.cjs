const {test}=require('node:test')
const assert=require('node:assert/strict')
const {create}=require('../hardware.cjs')
const {spawnSync}=require('node:child_process')
const path=require('node:path')

function simulate(readonly=false){
 const calls=[]
 let state={schemeId:'a',plans:{a:'平衡',b:'测试'},profile:'performance',threshold:20,saver:false}
 const hw=create({readonly,notify(){},factory:()=>({stop(){},async ask(line){
    const req=JSON.parse(line)
    calls.push(req)
    if(req.action!=='list'){
      assert.equal(req.scheme,state.schemeId)
      const field={scheme:'schemeId',threshold:'threshold',mode:'profile'}[req.action]
      state={...state,[field]:field==='threshold'?Number(req.id):req.id}
    }
    return state
 }})})
 const run=(action,id)=>hw.run({mode:'battery',action,id})
 return {hw,run,calls}
}
const wait=()=>new Promise(done=>setImmediate(done))

test('battery changes follow the active scheme, validate choices and read back state',async()=>{
 const {hw,run,calls}=simulate()
 assert.equal(run('mode','efficiency'),false)
 run('list');await wait()
 assert.equal(run('mode','unknown'),false)
 assert.equal(run('scheme','unknown'),false)
 for(const n of ['-1','00','1e2','101','5.5',''])assert.equal(run('threshold',n),false)
 assert.equal(calls.length,1)
 for(const [action,id] of [['mode','efficiency'],['scheme','b'],['threshold','0'],['threshold','100']]){
   assert.ok(run(action,id))
   await wait()
 }
 assert.equal(hw.state.battery.profile,'efficiency')
 assert.equal(hw.state.battery.schemeId,'b')
 assert.equal(hw.state.battery.threshold,100)
 assert.equal(calls.length,5)
 hw.state.battery.saver=true
 assert.equal(run('mode','performance'),false)
 hw.stop()
})

test('read-only smoke configuration sends no power changes', async()=>{
 const {hw,run,calls}=simulate(true)
 run('list');await wait()
 assert.equal(run('scheme','b'),false)
 assert.equal(run('mode','efficiency'),false)
 assert.equal(run('threshold','100'),false)
 assert.deepEqual(calls,[{action:'list'}])
 hw.stop()
})

test('native helper reads current plan and rejects stale or unsupported requests', {skip:process.platform!=='win32'},()=>{
 const exe=path.resolve(__dirname,'../native/PowerMode.exe')
 const result=spawnSync(exe,[],{encoding:'utf8',windowsHide:true,input:'{"action":"list"}\n{"action":"unknown"}\n{"action":"list"}\n'})
 assert.equal(result.status,0)
 const [before,bad,after]=result.stdout.trim().split(/\r?\n/).map(s=>JSON.parse(s))
 assert.ok(before.plans[before.schemeId])
 assert.ok(bad.error)
 for(const key of ['profile','schemeId','threshold'])assert.equal(before[key],after[key])
})
