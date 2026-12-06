import { MAD60_KEY_FEATURES, mad60KeysOp } from "./keyboard-mad60-keys";
import { mad60LightingOp, mad60Sections, mad60Write, isMad60Setting } from "./keyboard-mad60-settings";
import { mad60AdvancedSections, writeMad60Advanced, isMad60AdvancedControl } from "./keyboard-mad60-advanced";
import { mad60MacroPanel, macroGeometry } from "./keyboard-mad60-macros";
import { mad60Calibration, mad60Calibrating, setMad60Calibration } from "./keyboard-mad60-calibration";
import { profileControls, readMad60Profile, restoreMad60Profile } from "./keyboard-mad60-profile";
import { mad60ExtraSections, isMad60Extra, writeMad60Extra } from "./keyboard-mad60-extras";
import { exportMad60Fgg, importMad60Fgg } from "./keyboard-mad60-fgg";

export const mad60Features = {...MAD60_KEY_FEATURES, lighting:true};
export async function checkMad60(client:any) {
  const p=await client.madCommand([1]), f=await client.madCommand([2,0x96]);
  if (p[1]!==0 || p[2]!==9 || f[5]!==1 || f[6]!==6) throw new Error("The local MAD60 editor supports firmware 1.06 and protocol 9.");
}
export async function mad60Tabs(client:any,status:any) {
  const geometry=await macroGeometry(client);
  return {macros:mad60MacroPanel(geometry.count),advanced:[
    ...await mad60Sections(client,status),
    ...await mad60AdvancedSections(client),
    {title:"Calibration",controls:[await mad60Calibration(client)]},
    {title:"Profile files",controls:[...profileControls,
      {id:"mad60.fgg.save",label:"Export for FGG HUB",kind:"saveFile",current:null,
       options:[{value:"MAD60.mad-keyboard-config",label:"Export…"}]},
      {id:"mad60.fgg.load",label:"Import from FGG HUB",kind:"openFile",current:null,
       description:"Load a compatible MAD60 configuration previously exported from FGG HUB.",
       options:[{value:"mad-keyboard-config",label:"Import…"}]},
    ]},
    ...mad60ExtraSections(),
  ]};
}
export async function mad60Op(client:any,op:string,args:any) {
  if(op==="calibrationStatus") return mad60Calibration(client,true);
  if(mad60Calibrating() && (op.startsWith("set") || op.startsWith("save"))) throw new Error("Finish keyboard calibration first.");
  if (["lighting","setLighting","keyColours","setKeyColours","saveColours"].includes(op)) return mad60LightingOp(client,op,args);
  return mad60KeysOp(client,op,args);
}
export async function mad60Control(client:any,action:string,value:unknown) {
  const id=action.replace(/^control:/,"");
  if(id==="mad60.calibration") await setMad60Calibration(client,value);
  else if(mad60Calibrating()) throw new Error("Finish keyboard calibration first.");
  else if(id==="mad60.profile.save") return JSON.stringify(await readMad60Profile(client),null,2);
  else if(id==="mad60.profile.load") await restoreMad60Profile(client,value);
  else if(id==="mad60.fgg.save") return exportMad60Fgg(client);
  else if(id==="mad60.fgg.load") await importMad60Fgg(client,value);
  else if(isMad60Extra(id)) return writeMad60Extra(client,id,value);
  else if(isMad60Setting(id)) await mad60Write(client,id,value);
  else if(isMad60AdvancedControl(action)) await writeMad60Advanced(client,action,value);
  else throw new Error("Unknown MAD60 setting.");
  return null;
}
