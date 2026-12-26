const test=require('node:test'),assert=require('node:assert/strict'),model=require('../ui/cooling-model.js')
test('recommended curves follow the sensor domain',()=>{assert.equal(model.kind('hydro.0'),'liquid');assert.equal(model.kind('board.1','gpu.1'),'gpu');assert.equal(model.curve('hydro.0').at(-1).temperature,60)})
test('curve parser rejects unsafe and ambiguous data',()=>{for(const text of ['30:0\n60:100','60:40\n30:100','30:90\n60:40','NaN:40\n60:100',':40\n60:100','30:40:50\n60:100'])assert.throws(()=>model.parse(text));assert.equal(model.parse('30:40\n60:100').length,2)})
test('curve presets are independent edits',()=>{const a=model.curve('gpu.1');a[0].duty=99;assert.equal(model.curve('gpu.1')[0].duty,30)})
