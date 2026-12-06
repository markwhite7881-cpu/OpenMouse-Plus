import assert from "node:assert/strict";
import test from "node:test";
import { build } from "esbuild";
import { fileURLToPath } from "node:url";
const built=await build({entryPoints:[fileURLToPath(new URL("../js/keyboard-mad60-calibration.ts",import.meta.url))],
  bundle:true,write:false,format:"esm",platform:"node"});
const {mad60Calibration,setMad60Calibration,mad60Calibrating}=await import("data:text/javascript;base64,"+Buffer.from(built.outputFiles[0].contents).toString("base64"));

test("guided calibration is explicit, reads actual per-key progress, and can recover after interruption",async()=>{
  const writes=[];
  let fail=false;
  const client={async madCommand(bytes) {
    const reply=new Uint8Array(32);reply.set(bytes);
    if(bytes[0]===3){
      if(fail)throw Error("unplugged");
      writes.push(bytes);
    } else {
      assert.deepEqual(bytes.slice(0,5),[2,0x96,0x1c,0,0]);
      for(let i=0;i<bytes[7];i++)reply[12+5*i]=(bytes[6]+i===15)?0:255;
    }
    return reply;
  }};
  assert.deepEqual(writes,[]);
  assert.match((await mad60Calibration(client)).options[0].label,/Choose/);
  await setMad60Calibration(client,0);
  assert.ok(mad60Calibrating());
  const status=await mad60Calibration(client,true);
  assert.match(status.options[0].label,/60 of 61/);
  assert.match(status.description,/Q/);
  await assert.rejects(setMad60Calibration(client,0),/already/);
  fail=true;
  await assert.rejects(setMad60Calibration(client,1),/unplugged/);
  assert.ok(mad60Calibrating());
  fail=false;
  await setMad60Calibration(client,1);
  assert.equal(mad60Calibrating(),false);
  assert.deepEqual(writes,[[3,0x96,0x18],[3,0x96,0x19]]);
});
