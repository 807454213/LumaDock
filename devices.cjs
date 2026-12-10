const {spawn}=require('node:child_process')
const {createInterface}=require('node:readline')
const path=require('node:path')
function channel(exe,args=[]){
 let child,queue=[],again=0
 function close(proc){
   if(!proc||proc!==child)return
   child=null
   proc.kill()
   again=Date.now()+1500
   queue.splice(0).forEach(done=>done(null))
 }
 function ask(line,timeoutMs){
   if(!child){
     if(Date.now()<again)return Promise.resolve(null)
     const proc=child=spawn(exe,args,{windowsHide:true,stdio:['pipe','pipe','ignore']})
     proc.stdin.on('error',()=>close(proc))
     proc.on('exit',()=>close(proc)).on('error',()=>close(proc))
     createInterface({input:proc.stdout}).on('line',raw=>{
       if(child!==proc)return
       try{const data=JSON.parse(raw.replace(/^\uFEFF/,''));queue.shift()?.(data)}
       catch{close(proc)}
     })
   }
   const proc=child
   return new Promise(resolve=>{
     const timeout=setTimeout(()=>close(proc),timeoutMs??(line==='get'?7000:20000))
     queue.push(v=>{clearTimeout(timeout);resolve(v)})
     proc.stdin.write(line+'\n')
   })
 }
 return {ask,stop:()=>close(child)}
}
const folder=path.join(__dirname,'native')
const av=channel(path.join(folder,'Controls.exe'))
const radio=channel(path.join(process.env.SystemRoot,'System32','WindowsPowerShell','v1.0','powershell.exe'),
 ['-NoLogo','-NoProfile','-NonInteractive','-Command',require('node:fs').readFileSync(path.join(folder,'Radio.ps1'),'utf8').replace(/^\uFEFF/,'')])
const initial={volume:null,muted:null,brightness:null,wifi:null,bluetooth:null,awake:false}
function controller({powerSaveBlocker,notify,readonly=false}){
 const state={...initial},busy=new Set(),pending=new Map()
 let blocker,stopped=false,timer
 function emit(){if(!stopped)notify({...state})}
 async function update(device,cmd='get'){
   if(stopped)return
   if(busy.has(device)){
     if(cmd!=='get')pending.get(device).set(cmd.split(' ')[0],cmd)
     return
   }
   busy.add(device);pending.set(device,new Map())
   try{
     do{
       let data=await device.ask(cmd)
       if(device===radio&&cmd!=='get'&&data&&!data.error){
         await new Promise(resolve=>setTimeout(resolve,650))
         if(stopped)return
         data=await device.ask('get')
       }
       if(stopped)return
       const keys=device===av?['volume','muted']:['wifi','bluetooth']
       for(const k of keys)state[k]=data?.[k]??null
       if(cmd!=='get'){
         const [key,value]=cmd.split(' ')
         const actual=state[key==='mute'?'muted':key]
         state.error=actual==null||Math.abs(Number(actual)-Number(value))>(typeof actual==='number'?1:0)?
           (data?.error||'系统未应用更改，请检查设备权限。'):null
       }
       emit()
       const next=pending.get(device).entries().next().value
       cmd=next?.[1]
       if(next)pending.get(device).delete(next[0])
     }while(cmd)
   }finally{busy.delete(device)}
 }
 function read(){update(av);update(radio)}
 function set({key,value}={}){
   if(readonly||stopped)return false
   if(key==='awake'&&typeof value==='boolean'){
     if(value&&!blocker)blocker=powerSaveBlocker.start('prevent-display-sleep')
     if(!value&&blocker){powerSaveBlocker.stop(blocker);blocker=null}
     state.awake=value;state.error=null;emit();return true
   }
   if(!Object.hasOwn(initial,key)||state[key]==null)return false
   if(key==='brightness'||key==='brightnessWritable')return false
   if(key==='volume'){
     if(!Number.isFinite(value))return false
     value=Math.max(0,Math.min(100,Math.round(value)))
   }else if(typeof value!=='boolean')return false
   update(['wifi','bluetooth'].includes(key)?radio:av,(key==='muted'?'mute':key)+' '+Number(value))
   return true
 }
 return {state,read,set,start(){read();timer=setInterval(read,5000)},stop(){
   stopped=true;clearInterval(timer);av.stop();radio.stop()
   if(blocker)powerSaveBlocker.stop(blocker)
 }}
}
module.exports={controller,channel}
