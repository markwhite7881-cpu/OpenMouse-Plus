import { hidUsage } from "./keys";
import { MODIFIERS, nameOf, numbered, type MacroStep } from "./macros";

export async function macroGeometry(client: any) {
  const count = (await client.madCommand([0x0c]))[1];
  const sizeReply = await client.madCommand([0x0d]);
  const size = sizeReply[1] * 256 + sizeReply[2];
  if (!count || count > 32 || size < count || size > 32768) throw new Error("The keyboard reported invalid macro storage.");
  return { count, size };
}

export function mad60MacroPanel(count: number) {
  return { slots: numbered(count, "Macro"), buttons: [], maxSteps: 1024, modifiers: true, mouse: true, readable: true, eventEditor: true,
    note: "Record key presses and releases, or edit individual events. Assign the saved macro on the Keys tab.", warning: null };
}

export async function readBuffer(client: any, command: number, offset: number, size: number): Promise<number[]> {
  const bytes: number[] = [];
  while (bytes.length < size) {
    const at = offset + bytes.length, len = Math.min(28, size - bytes.length);
    const reply = await client.madCommand([command, at >> 8, at & 255, len]);
    if (reply[1] !== at >> 8 || reply[2] !== (at & 255) || reply[3] !== len) throw new Error("Unexpected buffer address in MAD60 reply.");
    bytes.push(...reply.slice(4, 4 + len));
  }
  return bytes;
}

export async function writeBuffer(client: any, get: number, set: number, offset: number, bytes: number[]) {
  for (let index = 0; index < bytes.length; index += 28) {
    const at = offset + index, chunk = bytes.slice(index, index + 28);
    await client.madCommand([set, at >> 8, at & 255, chunk.length, ...chunk]);
    const confirmed = await readBuffer(client, get, at, chunk.length);
    if (!chunk.every((b,i) => b === confirmed[i])) throw new Error("The keyboard kept different buffer contents.");
  }
}

export async function readMacroSlots(client: any, count: number, size: number) {
  const slots: number[][] = [];
  let current: number[] = [];
  for (let at = 0; at < size; at += 28) {
    for (const b of await readBuffer(client, 0x0e, at, Math.min(28,size-at))) {
      if (b !== 0) current.push(b);
      else {
        slots.push(current);
        if (slots.length === count) return slots;
        current = [];
      }
    }
  }
  throw new Error("The macro bank is missing its final slot marker.");
}

// DuckBread's mouse button order differs from the desktop editor's display order.
const MOUSE_KEYS = ["Mouse Left", "Mouse Right", "Mouse Middle", "Mouse Forward", "Mouse Back"];
const extendedName = (code: number) => {
  if (code >= 0xd1 && code <= 0xd5) return MOUSE_KEYS[code - 0xd1];
  if (code >= 0xe4 && code <= 0xe7) return ["Right Ctrl","Right Shift","Right Alt","Right Win"][code-0xe4];
  try { return nameOf(code); } catch { return "0x"+code.toString(16).padStart(4,"0"); }
};
function keycode(name: string) {
  const mouse = MOUSE_KEYS.indexOf(name);
  if (mouse >= 0) return 0xd1 + mouse;
  const right = ["Right Ctrl","Right Shift","Right Alt","Right Win"].indexOf(name);
  if (right >= 0) return 0xe4 + right;
  if (/^0x[0-9a-f]{4}$/i.test(name)) return parseInt(name.slice(2), 16);
  return MODIFIERS[name] ?? hidUsage(name);
}

export function decodeMacro(bytes: number[]): MacroStep[] {
  const steps: MacroStep[] = [];
  for (let i=0; i<bytes.length;) {
    if (bytes[i] !== 1) {
      const start = i;
      while (i < bytes.length && bytes[i] !== 1) i++;
      steps.push({ key: "Text: " + String.fromCharCode(...bytes.slice(start, i)), down: true, delay: 0 });
      continue;
    }
    i++;
    const op = bytes[i++];
    if (op === 4) {
      if (i+2 > bytes.length) throw new Error("Incomplete macro delay.");
      if (!steps.length) steps.push({ key: "Wait", down: true, delay: 0 });
      steps[steps.length-1].delay += bytes[i++]-1 + (bytes[i++]-1)*256;
      continue;
    }
    if (![1,2,3,5,6,7].includes(op) || i >= bytes.length) throw new Error("Unknown MAD60 macro action.");
    let code = bytes[i++];
    if (op >= 5) {
      if (i >= bytes.length) throw new Error("Incomplete macro key.");
      code |= bytes[i++] << 8;
    }
    const key = extendedName(code);
    if ([1,2,5,6].includes(op)) steps.push({ key, down:true, delay:0 });
    if ([1,3,5,7].includes(op)) steps.push({ key, down:false, delay:0 });
  }
  return steps;
}

export function encodeMacro(steps: MacroStep[]): number[] {
  if (!Array.isArray(steps) || steps.length > 1024) throw new Error("Too many macro steps.");
  const bytes: number[] = [];
  for (const step of steps) {
    if (typeof step.key !== "string" || typeof step.down !== "boolean" ||
        !Number.isInteger(step.delay) || step.delay < 0 || step.delay > 65535) throw new Error("Invalid macro step.");
    if (step.key.startsWith("Text: ")) {
      const literal = Array.from(step.key.slice(6), c => c.codePointAt(0)!);
      if (!literal.length || literal.some(c => c < 2 || c > 255)) throw new Error("Macro text must use characters from 2 to 255.");
      bytes.push(...literal);
    } else if (step.key !== "Wait") {
      const code = keycode(step.key);
      if (!code || !(code & 255)) throw new Error("This key cannot be encoded in the MAD60 macro bank.");
      if (code <= 255) bytes.push(1,step.down ? 2 : 3,code);
      else bytes.push(1,step.down ? 6 : 7,code & 255,code >> 8);
    }
    let left = step.delay;
    // The stock editor stores a delay after every event, even zero. A
    // 0xff low or high byte needs two delays to avoid the slot delimiter.
    do {
      let part = Math.min(left, 0xfefe);
      if ((part & 255) === 255) part -= 1;
      bytes.push(1,4,(part & 255)+1,(part >> 8)+1);
      left -= part;
    } while (left > 0);
  }
  return bytes;
}

export async function replaceMacroSlots(client: any, slots: number[][], next: number[][], size: number) {
  const pack = (bank: number[][]) => bank.flatMap(s => [...s,0]);
  const before = pack(slots), after = pack(next);
  if (after.length > size) throw new Error("The macro bank is full.");
  if (after.length > before.length) {
    const tail = await readBuffer(client,0x0e,before.length,after.length-before.length);
    // The factory tool leaves stale bytes after the final NUL when shrinking
    // a macro. This free space can be reused; keep it for exact rollback.
    before.push(...tail);
  }
  while (after.length < before.length) after.push(0);
  const start = after.findIndex((b,i) => b !== before[i]);
  if (start < 0) return;
  try {
    await writeBuffer(client,0x0e,0x0f,start,after.slice(start));
  } catch (error) {
    try { await writeBuffer(client,0x0e,0x0f,start,before.slice(start)); }
    catch { throw new Error("Macro writing was interrupted and the keyboard could not confirm restoration. Reconnect and reload."); }
    throw error;
  }
}

export async function mad60MacroOp(client:any, op:string, args:any) {
  const {count,size}=await macroGeometry(client);
  if (!Number.isInteger(args.slot) || args.slot<0 || args.slot>=count) throw new Error("Unknown macro slot.");
  const slots=await readMacroSlots(client,count,size);
  if (op==="read") return decodeMacro(slots[args.slot]);
  if (op!=="save") throw new Error("Unknown macro operation.");
  // Keep the original encoding when the visible events are unchanged. For
  // instance, a compact TAP instruction can display as press + release.
  let previous: MacroStep[] | undefined;
  try { previous = decodeMacro(slots[args.slot]); } catch { /* a malformed slot may be replaced */ }
  if (Array.isArray(args.steps) && previous?.length === args.steps.length && previous.every((step, i) => {
    const next = args.steps[i];
    return step.key === next?.key && step.down === next.down && step.delay === next.delay;
  })) return true;
  const next=slots.slice();
  next[args.slot]=encodeMacro(args.steps);
  await replaceMacroSlots(client, slots, next, size);
  return true;
}
