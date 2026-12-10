const {spawn}=require('node:child_process')
const {createInterface}=require('node:readline')
const path=require('node:path')
module.exports=function workspace(screen,update,log){
 let child,key='',stopped=false,retry,desired
 function apply(){
   if(stopped||!desired)return
   if(!child){
     const proc=child=spawn(path.join(__dirname,'native','BarSpace.exe'),[],{windowsHide:true,stdio:['pipe','pipe','ignore']})
     const lost=()=>{
       if(proc!==child)return
       child=null;key='';update(null)
       if(!stopped&&desired){clearTimeout(retry);retry=setTimeout(apply,2500)}
     }
     proc.on('error',e=>{log(e);lost()})
     proc.stdin.on('error',()=>{proc.kill();lost()})
     proc.once('exit',lost)
     createInterface({input:proc.stdout}).on('line',line=>{
       if(stopped||proc!==child||!desired||line==='off')return
       if(line==='failed'){key='';update(null);clearTimeout(retry);retry=setTimeout(apply,2500);return}
       const [x,y,width,height]=line.split(' ').map(Number)
       if(![x,y,width,height].every(Number.isFinite)||width<1||height<1)return
       const rect=screen.screenToDipRect(null,{x,y,width,height})
       if(screen.getDisplayMatching(rect).id===desired.id)update(rect)
     })
   }
   const b=desired.bounds,mid=screen.dipToScreenPoint({x:b.x+Math.floor(b.width/2),y:b.y+Math.floor(b.height/2)})
   const next=[mid.x,mid.y,Math.round(39*desired.scaleFactor)].join(' ')
   if(next!==key){key=next;child.stdin.write(key+'\n')}
 }
 return {
   sync(display){
     desired=display
     if(display)apply()
     else if(key){key='';child?.stdin.write('off\n');update(null)}
   },
   stop(){stopped=true;clearTimeout(retry);if(child)child.stdin.end('quit\n')}
 }
}

module.exports.intersects=function(frame,bar){
 return !!frame&&frame.right>bar.x&&frame.left<bar.x+bar.width&&
   frame.bottom>bar.y&&frame.top<bar.y+bar.height-1
}
