const {test}=require('node:test')
const assert=require('node:assert/strict')
const FreeRGBUpdater=require('../ui/updater.js')

test('no release or current version leaves update action unavailable',async()=>{
 const updater=new FreeRGBUpdater({invoke:async()=>null})
 assert.equal(updater.available,null)
 await updater.check()
 assert.equal(updater.available,null)
 assert.equal(updater.checked,true)
})
test('a new release becomes available and offline errors hide stale offers',async()=>{
 let offline=false
 const updater=new FreeRGBUpdater({invoke:async()=>{if(offline)throw Error('offline');return {version:'0.4.0'}}})
 await updater.check();assert.equal(updater.available.version,'0.4.0')
 offline=true;await updater.check()
 assert.equal(updater.available,null);assert.match(updater.error,/verificar/)
 offline=false;await updater.check();assert.equal(updater.error,'')
})
test('installation requires an offer and repeated clicks cannot start parallel updates',async()=>{
 let calls=0,resolve
 const updater=new FreeRGBUpdater({invoke:async action=>{
  if(action==='update_check')return {version:'0.4.0'}
  calls++;return new Promise(r=>resolve=r)
 }})
 await updater.install();assert.equal(calls,0)
 await updater.check()
 const pending=updater.install()
 await updater.install();await updater.check()
 assert.equal(calls,1);assert.equal(updater.installing,true)
 resolve();await pending
 // Remains disabled while the application exits and restarts.
 assert.equal(updater.installing,true)
})
test('failed installation keeps the application usable and allows retry',async()=>{
 let calls=0,notice=''
 const updater=new FreeRGBUpdater({notify:s=>notice=s,invoke:async action=>{
  if(action==='update_check')return {version:'0.4.0'}
  calls++;throw Error('checksum inválido')
 }})
 await updater.check();await updater.install()
 assert.equal(updater.installing,false);assert.match(notice,/checksum inválido/)
 assert.equal(updater.available.version,'0.4.0')
 await updater.install();assert.equal(calls,2)
})
