const {test}=require('node:test')
const assert=require('node:assert/strict')
const vm=require('node:vm')
const fs=require('node:fs')

// Run the actual animation loop against a deliberately stalled transport.
function fixture(){
 const source=fs.readFileSync('ui/app.js','utf8')
 const loop=source.slice(source.indexOf('function tick(){'),source.indexOf("let registered=''"))
 let now=0,resolve,reject,previews=0
 const calls=[],timers=[]
 const context={
  performance:{now:()=>now},
  document:{querySelectorAll:()=>{previews++;return []}},
  setTimeout:(fn,ms)=>timers.push({fn,ms}),
  connected:true,scanning:false,discovery:{pending:null,retry(){}},sending:false,
  nextSendAt:0,lastFrame:'',generation:0,trial:null,
  devices:[{outputs:[{key:'led'}]}],controlled:()=>true,
  effect:()=>({color:now}),palette:e=>[[e.color,0,0]],
  microphoneConfig:()=>({}),keyboardConfig:()=>({}),
  p:{e:3,devices:{},channels:{}},failures:{},modal:{open:false},
  testResponse(){},draw(){},toast(){},endTest(){},
  api:(action,frame)=>{calls.push({action,frame});return new Promise((a,b)=>{resolve=a;reject=b})}
 }
 vm.createContext(context)
 vm.runInContext(loop,context)
 return {context,calls,timers,setNow:v=>now=v,get previews(){return previews},
  resolve:async(errors={})=>{resolve(errors);await new Promise(setImmediate)},
  reject:async()=>{reject(Error('offline'));await new Promise(setImmediate)}}
}

test('slow hardware does not stop previews or queue animation frames',async()=>{
 const f=fixture()
 f.context.tick()
 assert.equal(f.calls.length,1)
 assert.equal(f.timers.length,1,'next preview is scheduled before the device replies')
 f.setNow(500);f.context.tick()
 f.setNow(1000);f.context.tick()
 assert.equal(f.previews,3)
 assert.equal(f.calls.length,1,'only one physical frame may be in flight')
 await f.resolve()
 f.setNow(1008);f.context.tick()
 assert.equal(f.calls.length,1,'slow transports also leave an idle interval between frames')
 f.setNow(1050);f.context.tick()
 assert.equal(f.calls.length,2)
 assert.equal(f.calls[1].frame.led[0][0],1050,'resume with the current color, not a queued color')
 await f.resolve()
})

test('fast transports are capped at twenty sends per second and unchanged colors are skipped',async()=>{
 const f=fixture()
 f.context.tick();await f.resolve()
 f.setNow(16);f.context.tick()
 f.setNow(32);f.context.tick()
 assert.equal(f.calls.length,1)
 f.setNow(50);f.context.tick();await f.resolve()
 assert.equal(f.calls.length,2)
 f.context.effect=()=>({color:50})
 f.setNow(100);f.context.tick()
 assert.equal(f.calls.length,2)
})

test('transport rejection releases the in-flight guard and preserves preview scheduling',async()=>{
 const f=fixture()
 f.context.tick();await f.reject()
 assert.equal(f.context.sending,false)
 assert.equal(f.context.connected,false)
 f.setNow(100);f.context.tick()
 assert.equal(f.previews,2)
 assert.equal(f.calls.length,1)
})
