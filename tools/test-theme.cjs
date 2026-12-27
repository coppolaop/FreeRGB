const assert=require('node:assert/strict')
const fs=require('node:fs')
const vm=require('node:vm')
const source=fs.readFileSync('ui/theme.js','utf8')
function boot(saved,dark=false,blocked=false){
 const root={dataset:{}},media={matches:dark,addEventListener(type,fn){assert.equal(type,'change');this.change=fn}}
 const storage={getItem(){if(blocked)throw Error();return saved},setItem(key,value){if(blocked)throw Error();assert.equal(key,'freeRGBTheme');saved=value}}
 const context={window:{matchMedia(query){assert.equal(query,'(prefers-color-scheme: dark)');return media}},document:{documentElement:root},localStorage:storage}
 vm.runInNewContext(source,context)
 return {theme:context.window.FreeRGBTheme,root,media,saved:()=>saved}
}
for(const dark of [false,true]){
 const app=boot(null,dark)
 assert.equal(app.theme.preference,'system')
 assert.equal(app.root.dataset.theme,dark?'dark':'light')
 app.media.matches=!dark;app.media.change()
 assert.equal(app.root.dataset.theme,dark?'light':'dark')
 for(const value of ['light','dark']){
  app.theme.set(value)
  assert.equal(app.saved(),value)
  app.media.matches=!app.media.matches;app.media.change()
  assert.equal(app.root.dataset.theme,value)
  assert.equal(boot(app.saved(),dark).root.dataset.theme,value)
 }
 app.theme.set('invalid');assert.equal(app.theme.preference,'dark')
 app.theme.set('system');assert.equal(app.root.dataset.theme,app.media.matches?'dark':'light')
}
assert.equal(boot('invalid',true).root.dataset.theme,'dark')
const blocked=boot(null,true,true)
blocked.theme.set('light');assert.equal(blocked.root.dataset.theme,'light')
console.log('Theme tests passed')
