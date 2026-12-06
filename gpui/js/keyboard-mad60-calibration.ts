import { MAD60_LAYOUT } from "./keyboard-mad60-keys";
let started = false;

// Read only the completion flag from each five-byte (ADC, travel, flag) record.
// Four records fit one 32-byte reply. Exclude the nine unpopulated positions.
async function completedKeys(client:any) {
  const done=new Set<number>();
  for(let offset=0;offset<70;offset+=4) {
    const count=Math.min(4,70-offset);
    const data=await client.madCommand([2,0x96,0x1c,0,0,0,offset,count]);
    if (data[6]!==offset || data[7]!==count) throw new Error("Unexpected MAD60 calibration reply.");
    for(let i=0;i<count;i++) if(data[12+5*i]!==0) done.add(offset+i);
  }
  return done;
}

export async function mad60Calibration(client:any, progress=false) {
  const done=started && progress ? await completedKeys(client) : null;
  const remaining=done ? MAD60_LAYOUT.filter(key=>!done.has(key.row*14+key.col)) : [];
  return {id:"mad60.calibration",label:"Calibrate magnetic switches",kind:"choice",current:-1,
    description:done && remaining.length ? "Still to calibrate: "+remaining.map(key=>key.label).join(", ") : "Release all keys before starting. Press each key fully, hold it for about a second, then release. Repeat until every key registers and choose Finish.",
    options:[{value:-1,label:started ? (done===null ? "Running" : "Running: "+(61-remaining.length)+" of 61 keys calibrated") : "Choose…"},
      ...(started?[]:[{value:0,label:"Start"}]),{value:1,label:"Finish"}]};
}
export async function setMad60Calibration(client:any, step:unknown) {
  if(step===-1) return;
  if(step!==0 && step!==1) throw new Error("Unknown calibration action.");
  if(step===0 && started) throw new Error("Calibration is already running.");
  await client.madCommand([3,0x96,step===0?0x18:0x19]);
  started=step===0;
}
export const mad60Calibrating = () => started;

