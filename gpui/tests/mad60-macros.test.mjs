import assert from "node:assert/strict";
import test from "node:test";
import { build } from "esbuild";
import { fileURLToPath } from "node:url";
const local = path => fileURLToPath(new URL(path, import.meta.url));
const bundle = await build({ entryPoints:[local("../js/keyboard-mad60-macros.ts")], bundle:true, write:false, format:"esm",
  platform:"node", alias:{"@tauri-apps/api/core":local("../js/shims/tauri-core.ts"),"@tauri-apps/api/event":local("../js/shims/tauri-event.ts")} });
const { decodeMacro, encodeMacro, mad60MacroOp } = await import("data:text/javascript;base64,"+Buffer.from(bundle.outputFiles[0].contents).toString("base64"));

test("MAD60 key events and pauses round-trip with the stock byte order",()=>{
  const steps=[{key:"Right Ctrl",down:true,delay:255},{key:"F12",down:true,delay:60000},{key:"F12",down:false,delay:2},{key:"Right Ctrl",down:false,delay:0}];
  const stored=encodeMacro(steps);
  assert.ok(stored.every(b=>b!==0));
  assert.deepEqual(decodeMacro(stored),steps);
  assert.deepEqual(decodeMacro([1,2,4,1,4,2,2,1,3,4]),[{key:"A",down:true,delay:257},{key:"A",down:false,delay:0}]);
});
test("FGG mouse actions, zero delays, long holds and keypad usages round-trip", () => {
  const mouse = ["Mouse Left", "Mouse Right", "Mouse Middle", "Mouse Forward", "Mouse Back"];
  mouse.forEach((key, index) => {
    const step = {key,down:true,delay:0};
    const data = [1, 2, 209 + index, 1, 4, 1, 1];
    assert.deepEqual(encodeMacro([step]), data);
    assert.deepEqual(decodeMacro(data), [step]);
  });
  for (const delay of [254, 255, 256, 65278, 65279, 65280, 65535]) {
    const steps = [{key:"0x0059",down:false,delay}];
    const data = encodeMacro(steps);
    assert.ok(data.every(b => b > 0 && b < 256));
    assert.deepEqual(decodeMacro(data),steps);
  }
});
test("reads literal text and pauses before the first key", () => {
  const data = [1,4,11,1,65,32,66,1,4,1,1];
  const steps = [{key:"Wait",down:true,delay:10},{key:"Text: A B",down:true,delay:0}];
  assert.deepEqual(decodeMacro(data),steps);
  assert.deepEqual(encodeMacro(steps),data);
});
test("saving unmodified compact TAP bytes leaves the bank untouched", async () => {
  const mem = [1,1,4,0], writes = [];
  const client = { async madCommand([cmd,hi,lo,len]) {
    const r = new Uint8Array(32);
    if (cmd === 0x0c) r[1] = 1;
    if (cmd === 0x0d) r[2] = mem.length;
    if (cmd === 0x0e) { r.set([hi,lo,len],1); r.set(mem.slice(lo,lo+len),4); }
    if (cmd === 0x0f) writes.push(cmd);
    return r;
  }};
  const steps = await mad60MacroOp(client,"read",{slot:0});
  await mad60MacroOp(client,"save",{slot:0,steps});
  assert.deepEqual(writes, []);
});
test("saving a macro preserves the adjacent slot and opaque bytes past the bank",async()=>{
  const mem=new Uint8Array(512);
  mem.set([0,1,2,5,1,3,5,0]); mem[50]=181;
  let failOnce=false;
  const client={ async madCommand(bytes) {
    const [cmd,hi,lo,len]=bytes;
    const r=new Uint8Array(32);r.set(bytes);
    if(cmd===0x0c)r[1]=2;
    if(cmd===0x0d)r.set([2,0],1);
    const offset=hi*256+lo;
    if(cmd===0x0e)r.set(mem.slice(offset,offset+len),4);
    if(cmd===0x0f){mem.set(bytes.slice(4),offset);if(failOnce){failOnce=false;throw Error("disconnect");}}
    return r;
  }};
  const read=slot=>mad60MacroOp(client,"read",{slot});
  const old=await read(1), steps=[{key:"A",down:true,delay:15},{key:"A",down:false,delay:0}];
  await mad60MacroOp(client,"save",{slot:0,steps});
  assert.deepEqual(await read(0),steps);assert.deepEqual(await read(1),old);assert.equal(mem[50],181);
  const snapshot=mem.slice();failOnce=true;
  await assert.rejects(mad60MacroOp(client,"save",{slot:0,steps:[]}),/disconnect/);
  assert.deepEqual(mem,snapshot);
});
