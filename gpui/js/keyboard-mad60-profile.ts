import { readMad60PerformanceProfile, restoreMad60PerformanceProfile, validateMad60PerformanceProfile } from "./keyboard-mad60-keys";
import { readMad60SettingsProfile, restoreMad60SettingsProfile, validateMad60SettingsProfile } from "./keyboard-mad60-settings";
import { readMad60AdvancedSlot, saveMad60AdvancedSlot } from "./keyboard-mad60-advanced";
import { macroGeometry, readBuffer, readMacroSlots, replaceMacroSlots, writeBuffer } from "./keyboard-mad60-macros";

const banks = {pair:11, mt:6, tgl:6, dks:16} as const;
const bankNames = Object.keys(banks) as (keyof typeof banks)[];
export const profileControls = [
  {id:"mad60.profile.save",label:"Export keyboard profile",kind:"saveFile",current:null,options:[{value:"MAD60.openmouse.json",label:"Export…"}]},
  {id:"mad60.profile.load",label:"Restore keyboard profile",kind:"openFile",current:null,options:[{value:"json",label:"Import…"}],
   description:"Applies a local OpenMouse profile to this keyboard, including keys, macros, triggers and lighting."},
];

async function identity(client:any) {
  const p=await client.madCommand([1]), f=await client.madCommand([2,0x96]);
  const layers=(await client.madCommand([0x11]))[1];
  if (p[2]!==9 || p[1]!==0 || layers!==4 || !f[5]) throw new Error("Unsupported MAD60 firmware layout.");
  return {format:"openmouse.mad60.v1",vid:0x373b,pid:0x105d,firmware:[f[5],f[6]],layers};
}
export async function readMad60Profile(client:any) {
  const header=await identity(client);
  const geometry=await macroGeometry(client);
  const advanced:Record<string,number[][]>={};
  for (const bank of bankNames) {
    advanced[bank]=[];
    for(let slot=0;slot<20;slot++) advanced[bank].push(Array.from(await readMad60AdvancedSlot(client,bank,slot)));
  }
  return {...header, keymap:await readBuffer(client,0x12,0,560), macros:await readMacroSlots(client,geometry.count,geometry.size),
    advanced, performance:await readMad60PerformanceProfile(client), settings:await readMad60SettingsProfile(client)};
}
const bytes=(value:any, length?:number)=>Array.isArray(value) && (length===undefined || value.length===length) &&
    value.every(b=>Number.isInteger(b) && b>=0 && b<=255);
const same=(a:unknown,b:unknown)=>JSON.stringify(a)===JSON.stringify(b);

export async function restoreMad60Profile(client:any, text:unknown) {
  if(typeof text!=="string" || text.length>512000) throw new Error("Choose a MAD60 profile exported by OpenMouse.");
  const wanted=JSON.parse(text);
  const header=await identity(client), geometry=await macroGeometry(client);
  if (!wanted || !Object.entries(header).every(([k,v])=>same(wanted[k],v))) throw new Error("This profile belongs to a different keyboard or firmware.");
  if (!bytes(wanted.keymap,560) || !Array.isArray(wanted.macros) || wanted.macros.length!==geometry.count ||
      !wanted.macros.every((s:any)=>bytes(s) && !s.includes(0)) ||
      wanted.macros.reduce((n:number,s:number[])=>n+s.length+1,0)>geometry.size) throw new Error("Invalid keymap or macro bank in the profile.");
  for(const name of bankNames) if (!Array.isArray(wanted.advanced?.[name]) || wanted.advanced[name].length!==20 ||
      !wanted.advanced[name].every((s:any)=>bytes(s,banks[name]))) throw new Error("Invalid advanced key slots in the profile.");
  validateMad60PerformanceProfile(wanted.performance);
  validateMad60SettingsProfile(wanted.settings);
  const before=await readMad60Profile(client);
  const undo:(()=>Promise<void>)[]=[];
  async function change<T>(previous:T,next:T,apply:(value:T)=>Promise<void>) {
    if(same(previous,next)) return;
    undo.push(()=>apply(previous));
    await apply(next);
  }
  try {
    await change(before.settings,wanted.settings,(v)=>restoreMad60SettingsProfile(client,v));
    await change(before.performance,wanted.performance,(v)=>restoreMad60PerformanceProfile(client,v));
    for (const bank of bankNames) for (let slot=0;slot<20;slot++) {
      await change(before.advanced[bank][slot],wanted.advanced[bank][slot],async v=>{
        await saveMad60AdvancedSlot(client,bank,slot,Uint8Array.from(v));
      });
    }
    await change(before.macros,wanted.macros,async v=>{
      const current=await readMacroSlots(client,geometry.count,geometry.size);
      await replaceMacroSlots(client,current,v,geometry.size);
    });
    await change(before.keymap,wanted.keymap,(v)=>writeBuffer(client,0x12,0x13,0,v));
  } catch(error) {
    const failures=[];
    for(const revert of undo.reverse()) { try { await revert(); } catch(e) { failures.push(e); } }
    if(failures.length) throw new Error("The import was interrupted and restoration was incomplete. Reconnect and restore your exported profile.");
    throw error;
  }
}
