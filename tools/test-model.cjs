const {test}=require('node:test')
const assert=require('node:assert/strict')
const vm=require('node:vm'),fs=require('node:fs')
const context={}
vm.createContext(context)
vm.runInContext(fs.readFileSync('ui/model.js','utf8')+'\nthis.RGBModel=RGBModel',context)
const model=context.RGBModel
const device=(id,key=id)=>({id,name:id,outputs:[{id:id+'/rgb',key,name:'RGB',enabled:true,legacyIndex:0}]})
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
test('legacy profile migration preserves custom target bindings and disabled outputs',()=>{
 const old={...model.profile('Antigo'),items:Array.from({length:10},()=>model.settings())}
 delete old.devices;delete old.channels
 old.items[7].color='#fedcba';old.items[7].e=1;old.items[7].b=42
 const state=model.load(JSON.stringify({profiles:[old],current:0,keys:[1,2,3,4],links:{native:7}}))
 model.ensure(state.profiles[0],[device('a','native'),device('b','unbound')])
 assert.equal(state.profiles[0].channels['a/rgb'].color,'#fedcba')
 assert.equal(state.profiles[0].devices.a.b,42)
 assert.equal(state.profiles[0].devices.a.e,1)
 assert.equal(state.profiles[0].channels['a/rgb'].b,100)
 assert.equal(state.profiles[0].channels['a/rgb'].enabled,true)
 assert.equal(state.profiles[0].channels['b/rgb'].enabled,false)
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
 assert.equal(imported.channels['a/rgb'].enabled,false)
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
