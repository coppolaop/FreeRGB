const {test}=require('node:test')
const assert=require('node:assert/strict')
const vm=require('node:vm'),fs=require('node:fs')
const context={}
vm.createContext(context)
vm.runInContext(fs.readFileSync('ui/model.js','utf8')+'\nthis.RGBModel=RGBModel',context)
const model=context.RGBModel
const device=(id,key=id)=>({id,name:id,outputs:[{id:id+'/rgb',key,name:'RGB',enabled:true,legacyIndex:0}]})

test('two-color effects survive save and import at every scope; older profiles gain a second color',()=>{
 const p=model.profile('Duas cores',5,'#ff0000')
 model.ensure(p,[device('a')])
 for(const value of [p,p.devices.a,p.channels['a/rgb']]){
  value.e=5;value.color2='#0000ff'
 }
 const saved=JSON.stringify({version:2,profiles:[p]})
 for(const restored of [model.load(saved).profiles[0],model.decode(saved)[0]]){
  for(const value of [restored,restored.devices.a,restored.channels['a/rgb']]){
   assert.equal(value.e,5)
   assert.equal(value.color2,'#0000ff')
  }
 }
 delete p.color2;delete p.devices.a.color2;delete p.channels['a/rgb'].color2
 const old=model.load(JSON.stringify({version:2,profiles:[p]})).profiles[0]
 for(const value of [old,old.devices.a,old.channels['a/rgb']])assert.equal(value.color2,'#00dcff')
 for(const invalid of ['red',null,123,'#12345']){
  p.color2=invalid
  assert.throws(()=>model.decode(JSON.stringify({profiles:[p]})))
 }
})

test('two-color output moves smoothly between endpoints, loops and applies brightness',()=>{
 const app=fs.readFileSync('ui/app.js','utf8')
 const functions=app.slice(app.indexOf('function colorShiftDuration('),app.indexOf('async function tick('))
 const render=vm.runInNewContext(functions+'\n(source,b,t,speed=50)=>palette(effectValue(source,b,t,speed))[0]')
 const source={e:5,color:'#ff0000',color2:'#0000ff'}
 const frame=(t,b=1)=>Array.from(render(source,b,t))
 assert.deepEqual(frame(0),[255,0,0])
 assert.deepEqual(frame(.000001),[255,0,0])
 assert.deepEqual(frame(1),[191,0,64])
 assert.deepEqual(frame(2),[128,0,128])
 assert.deepEqual(frame(4),[0,0,255])
 assert.deepEqual(frame(4,.5),[0,0,128])
 assert.deepEqual(frame(4,0),[0,0,0])
 assert.deepEqual(frame(6),[128,0,128])
 assert.deepEqual(frame(8),[255,0,0])
 const atSpeed=(speed,frames,time=1)=>{
  const value={...source}
  render(value,1,0,speed)
  for(let i=1;i<=frames;i++)render(value,1,time*i/frames,speed)
  return Array.from(render(value,1,time,speed))
 }
 assert.deepEqual(atSpeed(1,1),[219,0,36])
 assert.deepEqual(atSpeed(50,1),[191,0,64])
 assert.deepEqual(atSpeed(100,1),[85,0,170])
 for(const [speed,duration] of [[1,7],[50,4],[100,1.5]])assert.deepEqual(atSpeed(speed,1,duration),[0,0,255])
 assert.deepEqual(atSpeed(50,12),atSpeed(50,1),'hardware latency does not change the selected speed')
 const uneven={e:5,color:'#0064ff',color2:'#640000'}
 render(uneven,1,0)
 assert.deepEqual(Array.from(render(uneven,1,2)),[50,50,128],'unequal RGB distances share the same progress')
 assert.deepEqual(Array.from(render(uneven,1,2,100)),[50,50,128],'changing speed preserves the current color')
 assert.deepEqual(Array.from(render(uneven,1,2.75,100)),[100,0,0])
 source.color2='#00ff00'
 assert.deepEqual(frame(1001),[255,0,0],'editing colors restarts the transition')
 assert.deepEqual(Array.from(render({...source,color2:source.color},1,Math.PI)),[255,0,0])
})

test('color cycle blends the spectrum, loops and preserves its position across speed changes',()=>{
 const app=fs.readFileSync('ui/app.js','utf8')
 const functions=app.slice(app.indexOf('function colorShiftDuration('),app.indexOf('async function tick('))
 const render=vm.runInNewContext(functions+'\n(source,b,t,speed=50)=>palette(effectValue(source,b,t,speed))[0]')
 const source={e:3,color:'#795aff'}
 const frame=(t,b=1,speed=50)=>Array.from(render(source,b,t,speed))
 assert.deepEqual(frame(0),[255,0,0])
 assert.deepEqual(frame(2),[255,128,0])
 assert.deepEqual(frame(4),[255,255,0])
 assert.deepEqual(frame(8),[0,255,0])
 assert.deepEqual(frame(12),[0,255,255])
 assert.deepEqual(frame(16),[0,0,255])
 assert.deepEqual(frame(20),[255,0,255])
 assert.deepEqual(frame(24),[255,0,0])
 assert.deepEqual(frame(24,.5),[128,0,0])
 assert.deepEqual(frame(24,0),[0,0,0])
 assert.deepEqual(frame(24,1,100),[255,0,0])
 assert.deepEqual(frame(25.5,1,100),[255,255,0])
 for(const [speed,duration] of [[1,7],[50,4],[100,1.5]]){
  const value={...source}
  render(value,1,0,speed)
  assert.deepEqual(Array.from(render(value,1,duration,speed)),[255,255,0])
  assert.deepEqual(Array.from(render(value,1,duration*6,speed)),[255,0,0])
 }
 const value={...source}
 render(value,1,0)
 for(let i=1;i<=100;i++)render(value,1,i*.04)
 assert.deepEqual(Array.from(render(value,1,4)),[255,255,0],'frame count does not change the cycle timing')
})

test('documented Corsair keyboard variants preserve separate configurable lock colors',()=>{
 const registry=fs.readFileSync('src/button_devices.rs','utf8')
 assert.deepEqual(Array.from(model.nativeKeyboards).sort(),[...registry.matchAll(/id: "([^"]+)"/g)].map(m=>m[1]).sort())
 for(const id of model.nativeKeyboards){
  const p=model.profile(id)
  model.ensure(p,[device(id)])
  assert.equal(p.devices[id].windowsLock.locked,'#ff0000')
  p.devices[id].windowsLock.unlocked='#123456'
  assert.equal(model.decode(JSON.stringify({profiles:[p]}))[0].devices[id].windowsLock.unlocked,'#123456')
 }
 const p=model.profile('Unsupported')
 model.ensure(p,[device('corsair:k100')])
 assert.equal(p.devices['corsair:k100'].windowsLock,undefined)
})

test('standard HID bindings are opt-in, source bound, limited and survive restart',()=>{
 const p=model.profile('Bindings')
 assert.deepEqual(Array.from(model.cleanButtons()),[])
 const buttons=[{source:'raw:mouse:device-a',control:'mouse4',action:'profile'}, {source:'raw:mouse:device-b',control:'mouse4',action:'brightness'}]
 const restored=model.load(JSON.stringify({version:2,profiles:[p],buttons}))
 assert.equal(JSON.stringify(restored.buttons),JSON.stringify(buttons))
 for(const control of ['mouse1','mouse2','mouse3','F1','F12','F25','mute','capture','windowsLock'])assert.throws(()=>model.cleanButtons([{...buttons[0],control}]))
 for(const action of ['mute','unmute','mic','sound','windowsLock',2])assert.throws(()=>model.cleanButtons([{...buttons[0],action}]))
 assert.throws(()=>model.cleanButtons([buttons[0],buttons[0]]))
 assert.throws(()=>model.cleanButtons([{...buttons[0],source:'Logitech'}]))
 assert.throws(()=>model.cleanButtons(Array(65).fill(buttons[0])))
 for(let n=13;n<=24;n++)assert.equal(model.cleanButtons([{...buttons[0],control:'F'+n}])[0].control,'F'+n)
})

test('K95 brightness increments exactly ten points and wraps only above one hundred',()=>{
 for(let value=0;value<=100;value++)assert.equal(model.nextBrightness(value),value+10>100?0:value+10)
 assert.equal(model.nextBrightness(85),95)
 assert.equal(model.nextBrightness(95),0)
 let value=0
 for(let i=1;i<=10;i++){value=model.nextBrightness(value);assert.equal(value,i*10)}
 assert.equal(model.nextBrightness(value),0)
 for(const value of [-1,101,NaN,1.5,'50'])assert.throws(()=>model.nextBrightness(value))
})

test('K95 lock indicator colors migrate and survive profile import without saving lock state',()=>{
 const id='corsair:k95-platinum',p=model.profile('Teclado')
 p.devices[id]=model.settings()
 model.ensure(p,[device(id)])
 assert.equal(p.devices[id].windowsLock.locked,'#ff0000')
 assert.equal(p.devices[id].windowsLock.unlocked,'#00ff00')
 p.devices[id].windowsLock={locked:'#123456',unlocked:'#abcdef'}
 p.devices[id].windowsLocked=true
 const loaded=model.load(JSON.stringify({version:2,profiles:[p]})).profiles[0]
 assert.equal(loaded.devices[id].windowsLock.locked,'#123456')
 assert.equal(loaded.devices[id].windowsLocked,undefined)
 const imported=model.decode(JSON.stringify({profiles:[loaded]}))[0]
 assert.equal(imported.devices[id].windowsLock.unlocked,'#abcdef')
 imported.devices[id].windowsLock.locked='red'
 assert.throws(()=>model.decode(JSON.stringify({profiles:[imported]})))
})

test('Virtuoso microphone colors default on existing profiles and survive export and transport changes',()=>{
 const p=model.profile('Microfone')
 const id='corsair:virtuoso-se'
 p.devices[id]=model.settings()
 model.ensure(p,[device(id,'USB')])
 assert.equal(p.devices[id].microphone.muted,'#ff0000')
 assert.equal(p.devices[id].microphone.unmuted,'#00ff00')
 p.devices[id].microphone={enabled:false,muted:'#123456',unmuted:'#abcdef'}
 const imported=model.decode(JSON.stringify({profiles:[p]}))[0]
 model.ensure(imported,[device(id,'Slipstream')])
 assert.equal(imported.devices[id].microphone.enabled,false)
 assert.equal(imported.devices[id].microphone.muted,'#123456')
 assert.equal(imported.devices[id].microphone.unmuted,'#abcdef')
 const restored=model.load(JSON.stringify({version:2,profiles:[imported]}))
 assert.equal(restored.profiles[0].devices[id].microphone.muted,'#123456')
})

test('invalid imported microphone colors cannot reach the color editor',()=>{
 const p=model.profile('Inválido')
 const id='corsair:virtuoso-se'
 model.ensure(p,[device(id)])
 p.devices[id].microphone.muted='red'
 assert.throws(()=>model.decode(JSON.stringify({profiles:[p]})))
 p.devices[id].microphone.muted='#ff0000'
 p.devices[id].microphone.enabled='true'
 assert.throws(()=>model.load(JSON.stringify({version:2,profiles:[p]})))
})
test('a fresh install has no predefined hardware',()=>{
 const state=model.load()
 assert.equal(Object.keys(state.profiles[0].devices).length,0)
 assert.equal(Object.keys(state.profiles[0].channels).length,0)
})
test('discovery adds settings only for the detected device',()=>{
 const p=model.profile('Teste')
 model.ensure(p,[device('a')])
 assert.deepEqual(Object.keys(p.devices),['a'])
 assert.deepEqual(Object.keys(p.channels),['a/rgb'])
})
test('reordering or disconnecting devices keeps settings with their identifiers',()=>{
 const p=model.profile('Teste')
 model.ensure(p,[device('a'),device('b')])
 p.channels['a/rgb'].color='#123456'
 p.channels['b/rgb'].b=20
 model.ensure(p,[])
 model.ensure(p,[device('b'),device('a')])
 assert.equal(p.channels['a/rgb'].color,'#123456')
 assert.equal(p.channels['b/rgb'].b,20)
})
test('transport changes keep the same channel preferences',()=>{
 const p=model.profile('Teste')
 model.ensure(p,[device('a','USB')])
 p.channels['a/rgb'].e=1
 p.channels['a/rgb'].enabled=false
 model.ensure(p,[device('a','Wireless')])
 assert.equal(p.channels['a/rgb'].e,1)
 assert.equal(p.channels['a/rgb'].enabled,false)
})
test('legacy profile migration preserves custom target bindings and off flags',()=>{
 const old={...model.profile('Antigo'),items:Array.from({length:10},()=>model.settings())}
 delete old.devices;delete old.channels
 old.items[7].color='#fedcba';old.items[7].e=1;old.items[7].b=42
 old.items[0].on=false
 const state=model.load(JSON.stringify({profiles:[old],current:0,keys:[1,2,3,4],links:{native:7}}))
 model.ensure(state.profiles[0],[device('a','native'),device('b','unbound')])
 assert.equal(state.profiles[0].channels['a/rgb'].color,'#fedcba')
 assert.equal(state.profiles[0].devices.a.b,42)
 assert.equal(state.profiles[0].devices.a.e,1)
 assert.equal(state.profiles[0].channels['a/rgb'].b,100)
 assert.equal(state.profiles[0].channels['a/rgb'].enabled,true)
 assert.equal(state.profiles[0].channels['b/rgb'].on,false)
 assert.equal(state.keys[0],1)
})
test('both old and new profile exports remain importable',()=>{
 const p=model.profile('Novo')
 model.ensure(p,[device('a')])
 p.channels['a/rgb'].b=31
 assert.equal(model.decode(JSON.stringify({profiles:[p]}))[0].channels['a/rgb'].b,31)
 const old={...p,items:Array.from({length:10},()=>model.settings())}
 const imported=model.decode(JSON.stringify({profiles:[old]}))[0]
 model.ensure(imported,[device('a')])
 assert.equal(imported.channels['a/rgb'].enabled,true)
})
test('new primary channels follow the profile and alternate routes stay disabled',()=>{
 const p=model.profile('Teste')
 const d=device('ram')
 d.outputs.push({id:'ram/alternate',key:'alternate',enabled:false,legacyIndex:null})
 model.ensure(p,[d])
 assert.equal(p.channels['ram/rgb'].enabled,true)
 assert.equal(p.channels['ram/alternate'].enabled,false)
})
test('a channel left unconfigured by the previous migration is recovered',()=>{
 const p=model.profile('Teste')
 p.devices.ram=model.settings()
 p.channels['ram/rgb']={...model.settings(),enabled:false}
 model.ensure(p,[device('ram')])
 assert.equal(p.channels['ram/rgb'].enabled,true)
 assert.equal(p.channels['ram/rgb'].enabledSource,'default')
})
test('explicitly disabled channels stay disabled after rediscovery and serialization',()=>{
 const p=model.profile('Teste')
 p.devices.ram=model.settings()
 p.channels['ram/rgb']={...model.settings(),enabled:false,enabledSource:'user'}
 const restored=model.decode(JSON.stringify({profiles:[p]}))[0]
 model.ensure(restored,[device('ram')])
 assert.equal(restored.channels['ram/rgb'].enabled,false)
})
test('repair does not override an explicitly switched-off device',()=>{
 const p=model.profile('Teste')
 p.devices.ram={...model.settings(),on:false}
 p.channels['ram/rgb']={...model.settings(),enabled:false}
 model.ensure(p,[device('ram')])
 assert.equal(p.channels['ram/rgb'].enabled,false)
})
test('a disabled channel with a previous explicit binding is not silently re-enabled',()=>{
 const p=model.profile('Teste')
 p.devices.ram=model.settings()
 p.legacyLinks={native:3}
 p.channels['ram/rgb']={...model.settings(),enabled:false}
 model.ensure(p,[device('ram','native')])
 assert.equal(p.channels['ram/rgb'].enabled,false)
 assert.equal(p.channels['ram/rgb'].enabledSource,'legacy')
})
test('an unknown device from another PC receives independent defaults',()=>{
 const p=model.profile('Teste')
 model.ensure(p,[device('old')])
 p.channels['old/rgb'].color='#ff0000'
 model.ensure(p,[device('different')])
 assert.equal(p.channels['different/rgb'].color,'#795aff')
 assert.notEqual(p.channels['old/rgb'],p.channels['different/rgb'])
})
test('invalid imported settings and prototype keys are rejected',()=>{
 assert.throws(()=>model.decode('{"profiles":[{}]}'))
 const p=model.profile('Teste')
 p.channels=JSON.parse('{"__proto__":{"on":true,"e":1,"color":"#123456","b":100,"enabled":true}}')
 assert.throws(()=>model.decode(JSON.stringify({profiles:[p]})))
})
