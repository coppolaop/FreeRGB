const {test}=require('node:test')
const assert=require('node:assert/strict')
const fs=require('node:fs'),path=require('node:path')

// Enforce the architectural boundary as well as the simulated Rust tests.
// Adding an audio setter to the LED/HID/background path must fail CI, even
// when synthetic event fixtures would not reproduce a new device packet.
test('native mute writes exist only in the explicit audio command handler',()=>{
 const writers=fs.readdirSync('src').filter(file=>file.endsWith('.rs')).flatMap(file=>{
  const source=fs.readFileSync(path.join('src',file),'utf8')
  return [...source.matchAll(/\.SetMute\s*\(/g)].map(()=>file)
 })
 assert.deepEqual(writers,['main.rs'],'background monitoring and HID modules must not have a native mute setter')
 const main=fs.readFileSync('src/main.rs','utf8')
 assert.deepEqual([...main.matchAll(/\btoggle\((true|false)\)/g)].map(m=>m[1]),['true','false'])
 const monitor=fs.readFileSync('src/microphone.rs','utf8')
 assert.match(monitor,/trait ReadMute\s*\{\s*fn read_muted\(/)
 assert.doesNotMatch(monitor,/fn (?:handle_button|apply_button|set_muted)\b/)
})

test('RGB observation remains read-only and physical actions require an opaque gesture',()=>{
 const receiver=fs.readFileSync('src/slipstream.rs','utf8')
 assert.doesNotMatch(receiver,/SetMute|set_audio_mute|headset_button_action/)
 const controller=fs.readFileSync('src/corsair.rs','utf8')
 assert.match(controller,/self\.microphone\.poll\(\)/)
 assert.doesNotMatch(controller,/handle_button|SetMute/)
 const main=fs.readFileSync('src/main.rs','utf8')
 assert.match(main,/fn headset_button_action\(press: headset_button::Press\)/)
 const input=fs.readFileSync('src/headset_button.rs','utf8')
 assert.doesNotMatch(input,/SetMute|set_audio_mute/)
 const press=input.match(/pub struct Press\s*\{([^}]+)\}/)
 assert.ok(press)
 assert.doesNotMatch(press[1],/pub\s/,'HID packets cannot manufacture a public intent')
})

test('multibrand bindings cannot route to microphone, audio or Windows-key suppression',()=>{
 const source=fs.readFileSync('src/standard_buttons.rs','utf8')
 const actions=source.match(/pub enum Action\s*\{([^}]+)\}/)
 assert.ok(actions)
 assert.deepEqual(actions[1].trim().split(/\s*,\s*/).filter(Boolean),['Profile','Brightness'])
 assert.doesNotMatch(source,/\.SetMute\s*\(|set_audio_mute\s*\(|headset_button_action\s*\(|SetWindowsHookEx|SendInput\s*\(/)
 assert.match(source,/dwFlags:\s*RIDEV_INPUTSINK\s*\|\s*RIDEV_DEVNOTIFY/)
 assert.doesNotMatch(source,/dwFlags:[^\n]*RIDEV_NOLEGACY/)
})
