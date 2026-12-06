import { describeViaKeycode } from "@openmouse/keyboard-protocol/via";
import { MAD60_LAYOUT } from "./keyboard-mad60-keys.ts";

// FGG DuckBread, product 105D, advanced-key format 1.03 (firmware 1.06).
// Pair thresholds are hundredths of a millimetre. A DKS record has four
// big-endian mask/keycode pairs; its trigger distances are fixed on this model.
export type Mad60AdvancedBank = "pair" | "mt" | "tgl" | "dks";
type Client = { madCommand(bytes: ArrayLike<number>): Promise<Uint8Array>; device?: { productId: number } };
type Option = { value: number | string; label: string };
const BANKS = { pair: "Opposing keys", mt: "Mod-tap", tgl: "Toggle", dks: "Dynamic keystroke" };
const SIZES = { pair: 11, mt: 6, tgl: 6, dks: 16 };
const SLOTS = 20;
const PREFIX = "mad60.advanced.";
const word = (b: Uint8Array, i: number) => b[i] * 256 + b[i + 1];
function putWord(b: Uint8Array, i: number, n: number) { b[i] = n >> 8; b[i + 1] = n & 255; }
const same = (a: Uint8Array, b: Uint8Array) => a.length === b.length && a.every((v, i) => v === b[i]);
function integer(value: unknown, min: number, max: number): number {
  if (typeof value !== "number" || !Number.isInteger(value) || value < min || value > max) throw new RangeError(`Choose a value from ${min} to ${max}.`);
  return value;
}
function checkBank(bank: string): asserts bank is Mad60AdvancedBank {
  if (!Object.hasOwn(BANKS, bank)) throw new Error("Unknown MAD60 advanced function.");
}
function header(bank: Mad60AdvancedBank, slot: number, write = false): number[] {
  checkBank(bank);
  integer(slot, 0, SLOTS - 1);
  if (bank === "mt" || bank === "tgl") return [0xfe, 0x0d, write ? 2 : 1, slot + (bank === "tgl" ? SLOTS : 0)];
  return [write ? 3 : 2, 0x96, bank === "pair" ? 0x20 : 0x0f, 0, 0, write ? 3 : 1, slot];
}
export async function readMad60AdvancedSlot(client: Client, bank: Mad60AdvancedBank, slot: number): Promise<Uint8Array> {
  const prefix = header(bank, slot);
  const request = bank === "pair" ? [...prefix, 0, slot] : prefix;
  const reply = await client.madCommand(request);
  if (reply.length !== 32 || !prefix.every((v, i) => reply[i] === v)) throw new Error("The MAD60 replied for a different advanced slot.");
  return reply.slice(prefix.length, prefix.length + SIZES[bank]);
}
export async function saveMad60AdvancedSlot(client: Client, bank: Mad60AdvancedBank, slot: number, data: ArrayLike<number>): Promise<void> {
  const prefix = header(bank, slot, true);
  if (data.length !== SIZES[bank] || !Array.from(data).every(n => Number.isInteger(n) && n >= 0 && n <= 255)) {
    throw new RangeError("The advanced slot has an invalid record.");
  }
  const bytes = Uint8Array.from(data);
  // The vendor SET places the destination index in both index fields,
  // including when clearing an entry. Firmware may return FF for an unused ID.
  if (bank === "pair") bytes[1] = slot;
  const echo = await client.madCommand([...prefix, ...bytes]);
  if (echo.length !== 32 || !prefix.every((v, i) => echo[i] === v)) throw new Error("The MAD60 did not acknowledge the advanced slot.");
  const actual = await readMad60AdvancedSlot(client, bank, slot);
  if (bank === "pair" && bytes[0] === 0 && actual[0] === 0) return;
  if (!same(bytes, actual)) throw new Error("The MAD60 returned different advanced settings after saving.");
}

const modeOptions = ["Off", "Rappy Snappy (deeper key wins)", "SOCD · last pressed wins", "SOCD · prioritise first physical key",
  "SOCD · prioritise second physical key", "SOCD · neutral"].map((label, value) => ({ value, label }));
const outputs: Option[] = [{ value: 0, label: "None" }, ...Array.from({ length: 0x70 }, (_, i) => {
  const value = i + 4;
  return { value, label: describeViaKeycode(value, 9).title };
}),
  ...["Left Ctrl", "Left Shift", "Left Alt", "Left Win", "Right Ctrl", "Right Shift", "Right Alt", "Right Win"]
    .map((label, i) => ({ value: 0xe0 + i, label }))];
const stages = ["Start of press", "Bottom", "Start of release", "Top"];
const patterns: Option[] = Array.from({ length: 16 }, (_, mask) => {
  const selected = stages.filter((_, i) => mask & (1 << i));
  const value = stages.reduce((all, _, i) => all | ((mask >> i & 1) << (3 * i)), 0);
  return { value, label: selected.length ? selected.join(" + ") : "Off" };
});
// The two intervening bits of a segment join adjacent contacts into a hold.
for (let start = 0; start < 3; start++) {
  for (let end = start + 1; end <= 3; end++) {
    const length = 3 * (end - start) - 1;
    patterns.push({ value: ((1 << length) - 1) << (start * 3), label: `Hold from ${stages[start].toLowerCase()} to ${stages[end].toLowerCase()}` });
  }
}
const matrixOptions = () => MAD60_LAYOUT.map(k => ({ value: k.row * 14 + k.col, label: k.label }));
function keyAt(bytes: Uint8Array, at: number) { return bytes[at] * 14 + bytes[at + 1]; }
const known = (options: Option[], value: number, label = "Current") => options.some(o => o.value === value) ? options :
  [...options, { value, label: `${label} (0x${value.toString(16).toUpperCase()})` }];
type Draft = { before: Uint8Array; next: Uint8Array };
type Editor = { bank: Mad60AdvancedBank; slot: number; action: number; drafts: Map<string, Draft> };
const editors = new Map<number, Editor>();
function editor(client: Client): Editor {
  const id = client.device?.productId ?? 0x105d;
  let state = editors.get(id);
  if (!state) {
    state = { bank: "pair", slot: 0, action: 0, drafts: new Map() };
    editors.set(id, state);
  }
  return state;
}
const choice = (id: string, label: string, current: number | string, options: Option[], description?: string) =>
  ({ id: PREFIX + id, label, kind: "choice", current, options, description });
const numberControl = (id: string, label: string, current: number, min: number, max: number, step: number, decimals: number, unit: string) =>
  ({ id: PREFIX + id, label, kind: "number", current, min, max, step, decimals, unit });
const toggle = (id: string, label: string, current: boolean) => ({ id: PREFIX + id, label, kind: "toggle", current });
const button = (id: string, label: string) => ({ id: PREFIX + id, label, kind: "button", current: null, options: [{ label, value: true }] });
export const isMad60AdvancedControl = (action: string) => action.startsWith("control:" + PREFIX);

export async function mad60AdvancedSections(client: Client) {
  const state = editor(client);
  const { bank, slot, action } = state;
  const id = `${bank}.${slot}`;
  const draft = state.drafts.get(id);
  const bytes = draft?.next ?? await readMad60AdvancedSlot(client, bank, slot);
  const controls: object[] = [
    choice("bank", "Function", bank, Object.entries(BANKS).map(([value, label]) => ({ value, label }))),
    choice("slot", "Onboard slot", slot, Array.from({ length: SLOTS }, (_, i) => ({ value: i, label: String(i + 1) })),
      bank === "pair" ? "The pair acts on the base layer." : `Assign ${bank === "dks" ? "DKS" : BANKS[bank]} ${slot + 1} on the Keys tab. All keys assigned to this slot use its settings.`),
  ];
  if (bank === "pair") {
    const positions = matrixOptions();
    controls.push(choice(id + ".mode", "Pair behaviour", bytes[0], known(modeOptions, bytes[0])),
      choice(id + ".first", "First physical key", keyAt(bytes, 6), known(positions, keyAt(bytes, 6))),
      choice(id + ".second", "Second physical key", keyAt(bytes, 8), known(positions, keyAt(bytes, 8))),
      toggle(id + ".global", "Use global actuation", !!bytes[4]));
    if (!bytes[4]) controls.push(numberControl(id + ".point", "Pair actuation", word(bytes, 2) / 100, 0.1, 3.5, 0.01, 2, "mm"));
    controls.push(toggle(id + ".rt", "Rapid trigger for pair", !!bytes[5]));
  } else if (bank === "dks") {
    const offset = action * 4;
    const mask = word(bytes, offset);
    controls.push(choice(id + ".action", "Output", action, Array.from({ length: 4 }, (_, i) => ({ value: i, label: String(i + 1) }))),
      choice(id + ".key" + action, "Output key", word(bytes, offset + 2), known(outputs, word(bytes, offset + 2))),
      choice(id + ".pattern" + action, "Travel events", mask, known(patterns, mask, "Custom")),
      { id: PREFIX + id + ".mask" + action, label: "Custom travel mask", kind: "text", current: (mask & 1023).toString(2).padStart(10, "0"),
        description: "Ten binary digits, highest bit first. Choose Travel events for a tap or a hold." });
  } else {
    controls.push(choice(id + ".tap", bank === "mt" ? "Tap key" : "Toggle key", word(bytes, 0), known(outputs, word(bytes, 0))));
    if (bank === "mt") controls.push(choice(id + ".hold", "Hold key", word(bytes, 2), known(outputs, word(bytes, 2))),
      numberControl(id + ".delay", "Hold delay", word(bytes, 4), 10, 1000, 10, 0, "ms"));
  }
  if (draft) controls.push(button(id + ".apply", "Save slot to keyboard"), button(id + ".discard", "Discard edits"));
  return [{ title: "Advanced keys", controls }];
}

function modify(bank: Mad60AdvancedBank, slot: number, field: string, value: unknown, bytes: Uint8Array): void {
  if (bank === "pair") {
    if (field === "mode") {
      const mode = integer(value, 0, 5);
      if (mode && !bytes[0]) {
        bytes[1] = slot;
        // Empty records have no threshold. Respect a threshold the user has already chosen.
        if (!word(bytes, 2)) putWord(bytes, 2, 40);
      }
      bytes[0] = mode;
      return;
    }
    if (field === "first" || field === "second") {
      const key = integer(value, 0, 69);
      if (!matrixOptions().some(o => o.value === key)) throw new RangeError("Choose a key present on the MAD60.");
      const at = field === "first" ? 6 : 8;
      bytes[at] = Math.floor(key / 14);
      bytes[at + 1] = key % 14;
      return;
    }
    if (field === "global" || field === "rt") {
      if (typeof value !== "boolean") throw new Error("Choose on or off.");
      bytes[field === "global" ? 4 : 5] = Number(value);
      return;
    }
    if (field === "point") {
      if (typeof value !== "number" || Math.abs(value * 100 - Math.round(value * 100)) > 1e-6) throw new Error("Choose a distance in 0.01 mm steps.");
      putWord(bytes, 2, integer(Math.round(value * 100), 10, 350));
      return;
    }
  } else if (bank === "dks") {
    const matched = /^(key|pattern|mask)([0-3])$/.exec(field);
    if (matched) {
      const offset = Number(matched[2]) * 4;
      if (matched[1] === "key") putWord(bytes, offset + 2, selectableOutput(value));
      else {
        let mask: number;
        if (matched[1] === "mask") {
          if (typeof value !== "string" || !/^[01]{10}$/.test(value.trim())) throw new RangeError("Enter ten binary digits.");
          mask = parseInt(value.trim(), 2);
        } else mask = integer(value, 0, 1023);
        putWord(bytes, offset, (word(bytes, offset) & ~1023) | mask);
      }
      return;
    }
  } else {
    if (field === "tap" || (bank === "mt" && field === "hold")) {
      putWord(bytes, field === "tap" ? 0 : 2, selectableOutput(value));
      return;
    }
    if (bank === "mt" && field === "delay") {
      const delay = integer(value, 10, 1000);
      if (delay % 10 !== 0) throw new RangeError("Choose a hold delay in 10 ms steps.");
      putWord(bytes, 4, delay);
      return;
    }
  }
  throw new Error("Unknown advanced slot setting.");
}

function selectableOutput(value: unknown): number {
  const key = integer(value, 0, 255);
  if (!outputs.some(o => o.value === key)) throw new RangeError("Choose an output key from the list.");
  return key;
}

async function validatePair(client: Client, slot: number, bytes: Uint8Array) {
  const indices = [keyAt(bytes, 6), keyAt(bytes, 8)];
  const physical = matrixOptions();
  if (indices[0] === indices[1] || !indices.every(index => physical.some(o => o.value === index))) {
    throw new RangeError("Choose two different physical keys for the pair.");
  }
  for (let i = 0; i < SLOTS; i++) {
    if (i === slot) continue;
    const other = await readMad60AdvancedSlot(client, "pair", i);
    if (other[0] && other[10] === bytes[10] && [keyAt(other, 6), keyAt(other, 8)].some(k => indices.includes(k))) {
      throw new Error(`One of these keys already belongs to pair ${i + 1}.`);
    }
  }
}

export async function writeMad60Advanced(client: Client, action: string, value: unknown): Promise<void> {
  if (!isMad60AdvancedControl(action)) throw new Error("Unknown MAD60 advanced control.");
  const control = action.slice(("control:" + PREFIX).length);
  const state = editor(client);
  if (control === "bank") {
    if (typeof value !== "string") throw new Error("Choose an advanced function.");
    checkBank(value);
    state.bank = value;
    return;
  }
  if (control === "slot") { state.slot = integer(value, 0, SLOTS - 1); return; }
  const matched = /^(pair|mt|tgl|dks)\.(\d+)\.([a-z0-9]+)$/.exec(control);
  if (!matched) throw new Error("Unknown advanced slot setting.");
  const bank = matched[1] as Mad60AdvancedBank;
  const slot = integer(Number(matched[2]), 0, SLOTS - 1);
  const field = matched[3];
  const id = bank + "." + slot;
  if (bank === "dks" && field === "action") { state.action = integer(value, 0, 3); return; }
  if (field === "discard") { state.drafts.delete(id); return; }
  const existing = state.drafts.get(id);
  if (field === "apply") {
    if (!existing) return;
    const current = await readMad60AdvancedSlot(client, bank, slot);
    if (!same(current, existing.before)) {
      if (same(current, existing.next)) { state.drafts.delete(id); return; }
      throw new Error("This slot changed on the keyboard. Discard the edits to read the new settings.");
    }
    const target = existing.next.slice();
    if (bank === "pair") {
      if (target[0]) await validatePair(client, slot, target);
      else {
        if (!existing.before[0]) throw new RangeError("Choose a pair behaviour before saving.");
        target.fill(0);
        target[1] = slot;
      }
    }
    await saveMad60AdvancedSlot(client, bank, slot, target);
    state.drafts.delete(id);
    return;
  }
  const before = existing?.before ?? await readMad60AdvancedSlot(client, bank, slot);
  const next = (existing?.next ?? before).slice();
  modify(bank, slot, field, value, next);
  if (same(before, next)) state.drafts.delete(id);
  else state.drafts.set(id, { before, next });
}
