import assert from "node:assert/strict";
import test from "node:test";
import { build } from "esbuild";
import { fileURLToPath } from "node:url";

const integrations = {
  "keys": ["readMad60PerformanceProfile","restoreMad60PerformanceProfile","validateMad60PerformanceProfile"],
  "settings": ["readMad60SettingsProfile","restoreMad60SettingsProfile","validateMad60SettingsProfile"],
  "advanced": ["readMad60AdvancedSlot","saveMad60AdvancedSlot"],
  "macros": ["macroGeometry","readBuffer","readMacroSlots","replaceMacroSlots","writeBuffer"],
};
const bundle=await build({entryPoints:[fileURLToPath(new URL("../js/keyboard-mad60-profile.ts",import.meta.url))],bundle:true,write:false,format:"esm",
  plugins:[{name:"fixture",setup(build){
    build.onResolve({filter:/^\.\/keyboard-mad60-/},args=>({path:args.path.split("-").at(-1),namespace:"fixture"}));
    build.onLoad({filter:/.*/,namespace:"fixture"},args=>({ contents:integrations[args.path].map(name=>
      "export const "+name+"=(...args)=>globalThis.mad60ProfileFixture."+name+"(...args)").join(";") }));
  }}]});
const {readMad60Profile,restoreMad60Profile}=await import("data:text/javascript;base64,"+Buffer.from(bundle.outputFiles[0].contents).toString("base64"));
test("invalid profiles cause no writes; an interrupted import restores the earlier sections",async()=>{
  const state={settings:{light:1},performance:{travel:1},macros:Array.from({length:16},()=>[]),keymap:Array(560).fill(0)};
  const writes=[];
  let interrupt=false;
  const sizes={pair:11,mt:6,tgl:6,dks:16};
  const valid=s=>{if(!Number.isFinite(s?.travel))throw Error("invalid travel")};
  globalThis.mad60ProfileFixture={
    readMad60SettingsProfile:()=>structuredClone(state.settings),validateMad60SettingsProfile:s=>assert.ok(s && s.light>=0),
    restoreMad60SettingsProfile:(_,s)=>{writes.push("settings");state.settings=structuredClone(s)},
    readMad60PerformanceProfile:()=>structuredClone(state.performance),validateMad60PerformanceProfile:valid,
    restoreMad60PerformanceProfile:(_,s)=>{writes.push("performance");state.performance=structuredClone(s);if(interrupt){interrupt=false;throw Error("disconnect")}},
    macroGeometry:()=>({count:16,size:7188}), readMacroSlots:()=>structuredClone(state.macros),
    replaceMacroSlots:(_,_old,next)=>{writes.push("macros");state.macros=structuredClone(next)},
    readBuffer:()=>[...state.keymap],writeBuffer:(_,_g,_s,_o,bytes)=>{writes.push("keymap");state.keymap=[...bytes]},
    readMad60AdvancedSlot:(_,bank)=>new Uint8Array(sizes[bank]),saveMad60AdvancedSlot:()=>{throw Error("unexpected advanced write")}
  };
  const client={madCommand:async frame=>frame[0]===1?[1,0,9]:frame[0]===0x11?[0x11,4]:[2,0x96,0,0,0,1,6]};
  const original=await readMad60Profile(client);
  await restoreMad60Profile(client,JSON.stringify(original));
  assert.deepEqual(writes,[]);
  for(const bad of [{...original,pid:0x1054},{...original,advanced:{}},{...original,keymap:[1]},{...original,performance:{travel:null}}]){
    await assert.rejects(restoreMad60Profile(client,JSON.stringify(bad)));
  }
  assert.deepEqual(writes,[]);
  const edited={...original,settings:{light:0},performance:{travel:2}};
  interrupt=true;
  await assert.rejects(restoreMad60Profile(client,JSON.stringify(edited)),/disconnect/);
  assert.deepEqual(await readMad60Profile(client),original);
  await restoreMad60Profile(client,JSON.stringify(edited));
  assert.deepEqual(await readMad60Profile(client),edited);
  delete globalThis.mad60ProfileFixture;
});
