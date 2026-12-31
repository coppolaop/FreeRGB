// Coordinates discovery separately from rendering and LED frames.
class DeviceDiscovery {
 constructor({scan,changed,busy,onBegin,onResult,onError,onEnd,now=()=>Date.now(),interval=5000}){
  Object.assign(this,{scan,changed,busy,onBegin,onResult,onError,onEnd,now,interval})
  this.requested=true
  this.retryAt=0
  this.pending=null
  this.stopped=true
 }
 retry(){
  if(!this.retryAt)this.retryAt=this.now()+15000
 }
 async run(force){
  if(this.busy())return false
  if(!force&&this.retryAt&&this.now()<this.retryAt){
   // A cable handoff must not wait for an unrelated transport's backoff.
   try{if(!await this.changed())return false}
   catch{return false}
  }
  let refresh=force||this.requested||!!this.retryAt
  if(!refresh){
   try{refresh=await this.changed()}
   catch{this.retry();return false}
  }
  if(!refresh)return false
  if(this.busy())return false
  this.requested=false
  this.onBegin()
  try{
   const result=await this.scan()
   this.onResult(result)
   this.retryAt=result.retryRequired?this.now()+15000:result.targets.length?0:this.now()+30000
   return true
  }catch(error){
   this.retryAt=this.now()+15000
   this.onError(error)
   return false
  }finally{this.onEnd()}
 }
 check(force=false){
  if(this.pending)return this.pending
  this.pending=this.run(force).finally(()=>{this.pending=null})
  return this.pending
 }
 start(){
  if(!this.stopped)return
  this.stopped=false
  const loop=async()=>{
   await this.check()
   if(!this.stopped)this.timer=setTimeout(loop,this.interval)
  }
  loop()
 }
 stop(){
  this.stopped=true
  clearTimeout(this.timer)
 }
}
