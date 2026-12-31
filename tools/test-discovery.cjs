const {test}=require('node:test')
const assert=require('node:assert/strict')
const vm=require('node:vm')
const fs=require('node:fs')
const context={Date,setTimeout,clearTimeout}
vm.createContext(context)
vm.runInContext(fs.readFileSync('ui/discovery.js','utf8')+'\nthis.DeviceDiscovery=DeviceDiscovery',context)
const DeviceDiscovery=context.DeviceDiscovery
function fixture(extra={}){
 let scans=0,changed=false,busy=false,now=0,errors=0,result
 const controller=new DeviceDiscovery({
  scan:async()=>{scans++;return {targets:['A'],inventory:[]}},
  changed:async()=>changed,
  busy:()=>busy,
  now:()=>now,
  onBegin:()=>{},
  onResult:r=>{result=r},
  onError:()=>errors++,
  onEnd:()=>{},
  ...extra
 })
 return {controller,get scans(){return scans},get result(){return result},get errors(){return errors},
  setChanged:v=>changed=v,setBusy:v=>busy=v,setNow:v=>now=v}
}
test('startup discovers without a manual request, stable connections do not rescan',async()=>{
 const f=fixture()
 await f.controller.check()
 assert.equal(f.scans,1)
 await f.controller.check()
 assert.equal(f.scans,1)
 f.setChanged(true)
 await f.controller.check()
 assert.equal(f.scans,2)
})
test('concurrent requests share one discovery',async()=>{
 let resolve,count=0
 const f=fixture({scan:()=>{count++;return new Promise(r=>resolve=r)}})
 const first=f.controller.check()
 const second=f.controller.check()
 assert.equal(first,second)
 resolve({targets:['A']})
 await first
 assert.equal(count,1)
})
test('editing or a running frame defers discovery until idle',async()=>{
 const f=fixture()
 f.setBusy(true)
 await f.controller.check()
 assert.equal(f.scans,0)
 f.setBusy(false)
 await f.controller.check()
 assert.equal(f.scans,1)
})
test('a dialog opening during the connection check also defers discovery',async()=>{
 let resolve
 const f=fixture({changed:()=>new Promise(r=>resolve=r)})
 await f.controller.check()
 const pending=f.controller.check()
 f.setBusy(true)
 resolve(true)
 await pending
 assert.equal(f.scans,1)
})
test('transient scan failure retries automatically after backoff',async()=>{
 let count=0
 const f=fixture({scan:async()=>{count++;if(count===1)throw Error('temporarily offline');return {targets:['A']}}})
 await f.controller.check()
 assert.equal(f.errors,1)
 f.setNow(14999)
 await f.controller.check()
 assert.equal(count,1)
 f.setNow(15000)
 await f.controller.check()
 assert.equal(count,2)
 assert.deepEqual(f.result.targets,['A'])
})
test('a transport failure requests recovery without deleting saved bindings',async()=>{
 const links={'A':3}
 const f=fixture({onResult:()=>assert.equal(links.A,3)})
 await f.controller.check()
 f.controller.retry()
 f.setNow(15000)
 await f.controller.check()
 assert.equal(f.scans,2)
 assert.equal(links.A,3)
})
test('unplugging USB during failure backoff discovers the wireless route immediately',async()=>{
 const f=fixture()
 await f.controller.check()
 f.controller.retry()
 f.setNow(1000)
 await f.controller.check()
 assert.equal(f.scans,1,'unchanged topology keeps the failure backoff')
 f.setChanged(true)
 await f.controller.check()
 assert.equal(f.scans,2,'the new transport bypasses the remaining 14 seconds')
 assert.equal(f.controller.retryAt,0)
})
test('empty inventory retries after 30 seconds',async()=>{
 let count=0
 const f=fixture({scan:async()=>{count++;return {targets:[]}}})
 await f.controller.check()
 f.setNow(29999);await f.controller.check()
 assert.equal(count,1)
 f.setNow(30000);await f.controller.check()
 assert.equal(count,2)
})
test('partial native discovery retries even when USB devices were detected',async()=>{
 let count=0
 const f=fixture({scan:async()=>{count++;return {targets:['USB'],retryRequired:count===1}}})
 await f.controller.check()
 f.setNow(14999);await f.controller.check()
 assert.equal(count,1)
 f.setNow(15000);await f.controller.check()
 assert.equal(count,2)
 assert.equal(f.controller.retryAt,0)
})
test('start launches discovery and stop cancels background scheduling',async()=>{
 const f=fixture()
 f.controller.start()
 await f.controller.pending
 f.controller.stop()
 assert.equal(f.scans,1)
 assert.equal(f.controller.stopped,true)
})
