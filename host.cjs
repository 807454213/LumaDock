const {spawn}=require('node:child_process')
const {createInterface}=require('node:readline')
const path=require('node:path')
let host, waiting=[], lastStart=0
function reset(child){
  if(child!==host) return
  host=null
  child.kill()
  for(const p of waiting.splice(0)) p(null)
}
function request(command){
  if(!host){
    if(Date.now()-lastStart<3000) return Promise.resolve(null)
    lastStart=Date.now()
    const child=host=spawn(path.join(__dirname,'native','WindowHost.exe'),[],{windowsHide:true,stdio:['pipe','pipe','ignore']})
    for(const event of ['exit','error']) child.once(event,()=>reset(child))
    child.stdin.on('error',()=>reset(child))
    createInterface({input:child.stdout}).on('line',line=>{
      if(child!==host) return
      try{const value=JSON.parse(line); waiting.shift()?.(value)}catch{reset(child)}
    })
  }
  const child=host
  return new Promise(resolve=>{
    const timer=setTimeout(()=>reset(child),3000)
    waiting.push(v=>{clearTimeout(timer);resolve(v)})
    child.stdin.write(command+'\n')
  })
}
module.exports={request,stop:()=>host&&reset(host)}
