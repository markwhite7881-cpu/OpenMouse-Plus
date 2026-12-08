import { describeViaKeycode, viaKeycodePicker } from "@openmouse/keyboard-protocol/via";

// MAD60 HE Limited, USB 373b:105d. FGG's DuckBread V2 stores travel in
// hundredths of a millimetre. The ATK family's generic codec uses thousandths.
interface Client {
  madCommand(bytes: number[]): Promise<Uint8Array>;
}

export const MAD60_KEY_FEATURES = { actuation: true, remap: true, noSave: true };
const COLS = 14;
const SLOTS = 70;
const LAYERS = ["Normal", "Fn 1", "Fn 2 (Mac)", "Fn 3"];
const FIELDS = [
  { id: "travel", name: "Actuation point", min: 0.1, max: 3.5, hint: "Depth at which a key first registers." },
  { id: "rtPress", name: "Rapid trigger: press", min: 0.01, max: 3.5, hint: "Downward travel required to register again." },
  { id: "rtRelease", name: "Rapid trigger: release", min: 0.01, max: 3.5, hint: "Upward travel required to release." },
];

const span = (first: number, size: number) => Array.from({ length: size }, (_, i) => first + i);
const named = (first: number, labels: string[]) => labels.map((label, i) => ({ code: first + i, label }));
const slots = (start: number, count: number, name: string) => named(start, span(1, count).map(i => `${name} ${i}`));

// The basic usages have standard HID meanings. The high-byte actions below
// are the firmware's own keyboard, macro, lighting and advanced-key classes.
const basicGroups: Record<string, string> = {
  letters: "Letters", numbers: "Numbers", symbols: "Typing keys", function: "Function keys",
  navigation: "Navigation", keypad: "Keypad", modifiers: "Modifiers", special: "Special",
};
const basic = (code: number) => describeViaKeycode(code, 9);
const categories = [
  ...viaKeycodePicker(9, 4).filter(group => group.id in basicGroups).map(group => ({
    name: basicGroups[group.id], keys: group.keycodes.map(code => ({ code, label: basic(code).title })),
  })),
  { name: "System and media", keys: [...span(0xa8, 8), ...span(0xb1, 10), 0xbd, 0xbe, 0xc1, 0xc2]
    .map(code => ({ code, label: basic(code).title })) },
  { name: "Mouse", keys: [...named(0xcd, ["Move up", "Move down", "Move left", "Move right"]),
    ...slots(0xd1, 5, "Mouse button"), ...named(0xd9, ["Scroll up", "Scroll down", "Scroll left", "Scroll right"])] },
  { name: "Keyboard", keys: [
    { code: 0x5221, label: "Windows Fn" }, { code: 0x5223, label: "Mac Fn" },
    ...named(0x7e01, ["Swap WASD and arrows", "Switch Windows/Mac", "Toggle Windows key lock", "Switch rollover mode"]),
  ] },
  { name: "Lighting", keys: [...named(0x7820, ["Toggle lighting", "Next effect", "Previous effect", "Hue up", "Hue down"]),
    ...named(0x7827, ["Brightness up", "Brightness down", "Speed up", "Speed down"])] },
  { name: "Macros", keys: slots(0x7700, 16, "Macro") },
  { name: "Mod-tap", keys: slots(0x5700, 20, "Mod-tap") },
  { name: "Toggle keys", keys: slots(0x5714, 20, "Toggle") },
  { name: "Dynamic keystrokes", keys: slots(0x7e05, 20, "DKS") },
];
const choiceNames = new Map(categories.flatMap(group => group.keys).map(key => [key.code, key.label] as const));
function keyLabel(code: number) {
  if (code <= 0xff && (code < 0xcd || code >= 0xe0)) return basic(code).label;
  return choiceNames.get(code) ?? `0x${code.toString(16).padStart(4, "0")}`;
}

// Physical keycaps retain their identity after remapping. Null cells lie under
// wide keycaps and have a place in the wire tables but no physical switch.
const ROWS = [
  [0x29, ...span(0x1e, 10), 0x2d, 0x2e, 0x2a],
  [0x2b, 0x14, 0x1a, 0x08, 0x15, 0x17, 0x1c, 0x18, 0x0c, 0x12, 0x13, 0x2f, 0x30, 0x31],
  [0x39, 0x04, 0x16, 0x07, 0x09, 0x0a, 0x0b, 0x0d, 0x0e, 0x0f, 0x33, 0x34, null, 0x28],
  [0xe1, null, 0x1d, 0x1b, 0x06, 0x19, 0x05, 0x11, 0x10, 0x36, 0x37, 0x38, null, 0xe5],
  [0xe0, 0xe3, 0xe2, null, null, null, 0x2c, null, null, null, 0xe6, 0x65, 0xe4, 0x5221],
];
const edgeWidths = [[1, 2], [1.5, 1.5], [1.75, 2.25], [2.25, 2.75]];
export const MAD60_LAYOUT = ROWS.flatMap((codes, row) => {
  let x = 0;
  return codes.flatMap((standard, col) => {
    if (standard === null) return [];
    const w = row === 4 ? (col === 6 ? 6.25 : 1.25) : (col === 0 ? edgeWidths[row][0] : col === 13 ? edgeWidths[row][1] : 1);
    const key = { row, col, x, y: row, w, standard, label: keyLabel(standard) };
    x += w;
    return [key];
  });
});

function position(row: number, col: number) {
  if (!MAD60_LAYOUT.some(key => key.row === row && key.col === col)) throw new RangeError("Choose a physical MAD60 key.");
  return row * COLS + col;
}
function checkLayer(layer: number) {
  if (!Number.isInteger(layer) || layer < 0 || layer >= LAYERS.length) throw new RangeError("Unknown MAD60 layer.");
}
function word(bytes: Uint8Array, i: number) { return bytes[i] * 256 + bytes[i + 1]; }

// Validate the address as well as the opcode. Adjacent requests for a table
// share an opcode, so a delayed reply must never be used for another address.
async function read(client: Client, header: number[], size: number) {
  const reply = await client.madCommand(header);
  if (reply.length < header.length + size || header.some((v, i) => reply[i] !== v)) {
    throw new Error("The MAD60 returned an incomplete or mismatched data block.");
  }
  return reply.slice(header.length, header.length + size);
}

async function readLayer(client: Client, layer: number) {
  const bytes = new Uint8Array(SLOTS * 2);
  for (let i = 0; i < bytes.length; i += 28) {
    const offset = layer * bytes.length + i;
    bytes.set(await read(client, [0x12, offset >> 8, offset & 255, 28], 28), i);
  }
  return bytes;
}
const TRAVEL = 0x0d, RAPID = 0x0e;
type Channel = typeof TRAVEL | typeof RAPID;
const stride = (channel: Channel) => channel === TRAVEL ? 2 : 5;
const heHeader = (op: number, channel: Channel, index: number, count: number) =>
  [op, 0x96, channel, 0, 0, 0, index, count];

async function readTable(client: Client, channel: Channel) {
  const width = stride(channel);
  const capacity = Math.floor(24 / width);
  const bytes = new Uint8Array(SLOTS * width);
  for (let first = 0; first < SLOTS; first += capacity) {
    const count = Math.min(capacity, SLOTS - first);
    bytes.set(await read(client, heHeader(2, channel, first, count), count * width), first * width);
  }
  return bytes;
}

async function saveTable(client: Client, channel: Channel, table: Uint8Array) {
  // DuckBread commits a complete table: erase on the first packet, stage the
  // middle packets, commit on the last. The stock driver waits at each end.
  const width = stride(channel);
  const capacity = Math.floor(23 / width);
  for (let first = 0; first < SLOTS; first += capacity) {
    const count = Math.min(capacity, SLOTS - first);
    const flash = first === 0 ? 1 : first + count === SLOTS ? 2 : 0;
    const data = table.subarray(first * width, (first + count) * width);
    await client.madCommand([...heHeader(3, channel, first, count), flash, ...data]);
    if (flash !== 0) await new Promise(resolve => setTimeout(resolve, 200));
  }
  const confirmed = await readTable(client, channel);
  if (!confirmed.every((byte, i) => byte === table[i])) throw new Error("The MAD60 kept different trigger settings.");
  return confirmed;
}

function settings(travel: Uint8Array, rapid: Uint8Array, index: number) {
  const start = index * stride(RAPID);
  return { travel: word(travel, index * 2) / 100, mode: Number(rapid[start] !== 0),
    rtRelease: word(rapid, start + 1) / 100, rtPress: word(rapid, start + 3) / 100 };
}

async function readKeys(client: Client, layer: number) {
  checkLayer(layer);
  const codes = await readLayer(client, layer);
  // Actuation belongs to the physical switches; its tab always requests layer zero.
  const travel = layer === 0 ? await readTable(client, TRAVEL) : null;
  const rapid = layer === 0 ? await readTable(client, RAPID) : null;
  return {
    layer, layers: LAYERS.length, layerNames: LAYERS, stored: true, liveTravel: true, width: 15, fields: FIELDS,
    modes: [{ value: 0, label: "Off" }, { value: 1, label: "Rapid trigger" }], categories,
    keys: MAD60_LAYOUT.map(key => {
      const i = key.row * COLS + key.col;
      const code = word(codes, i * 2);
      return { ...key, code, label: keyLabel(code), standard: layer === 0 ? key.standard : code,
        standardLabel: layer === 0 ? key.label : "", actuation: travel && rapid ? settings(travel, rapid, i) : null };
    }),
  };
}

type Patch = { travel?: number; rtPress?: number; rtRelease?: number; mode?: number };
function validateSettings(patch: Patch, restoring = false) {
  if (!patch || typeof patch !== "object" || !Object.keys(patch).length) throw new RangeError("Choose a trigger setting.");
  for (const [id, value] of Object.entries(patch)) {
    if (id === "mode" && (value === 0 || value === 1)) continue;
    if (restoring && patch.mode === 0 && (id === "rtPress" || id === "rtRelease") && value === 0) continue;
    const field = FIELDS.find(f => f.id === id);
    if (!field || typeof value !== "number" || !Number.isFinite(value) || value < field.min || value > field.max
      || Math.abs(100 * value - Math.round(100 * value)) > 1e-8) throw new RangeError("Invalid MAD60 trigger setting.");
  }
}
function selectedKeys(keys: unknown) {
  if (!Array.isArray(keys) || !keys.length) throw new RangeError("Select at least one key.");
  return [...new Set(keys.map(pair => {
    if (!Array.isArray(pair) || pair.length !== 2) throw new RangeError("Invalid MAD60 key position.");
    return position(pair[0], pair[1]);
  }))];
}
function putMm(bytes: Uint8Array, offset: number, mm: number) {
  const value = Math.round(mm * 100);
  bytes[offset] = value >> 8;
  bytes[offset + 1] = value & 255;
}
async function writeSettings(client: Client, updates: { index: number; patch: Patch }[]) {
  // Read both tables before the first write. Empty matrix positions and all
  // unselected fields keep their original bytes, including unknown values.
  const previousTravel = await readTable(client, TRAVEL);
  const previousRapid = await readTable(client, RAPID);
  let travel = previousTravel.slice(), rapid = previousRapid.slice();
  for (const { index: i, patch } of updates) {
    if (patch.travel !== undefined) putMm(travel, i * 2, patch.travel);
    if (patch.mode !== undefined) rapid[i * 5] = patch.mode;
    if (patch.rtPress !== undefined) putMm(rapid, i * 5 + 3, patch.rtPress);
    if (patch.rtRelease !== undefined) putMm(rapid, i * 5 + 1, patch.rtRelease);
  }
  const started: [Channel, Uint8Array][] = [];
  try {
    if (travel.some((byte, i) => byte !== previousTravel[i])) {
      started.push([TRAVEL, previousTravel]);
      travel = await saveTable(client, TRAVEL, travel);
    }
    if (rapid.some((byte, i) => byte !== previousRapid[i])) {
      started.push([RAPID, previousRapid]);
      rapid = await saveTable(client, RAPID, rapid);
    }
  } catch (error) {
    // An interrupted transfer can leave a table erased or partly staged,
    // even when the current live readings still look normal. Recommit the
    // original bytes for every table we started, including earlier commits.
    const uncertain: string[] = [];
    for (const [channel, original] of started.reverse()) {
      try { await saveTable(client, channel, original); }
      catch { uncertain.push(channel === TRAVEL ? "actuation" : "rapid trigger"); }
    }
    if (uncertain.length) throw new Error(`Original ${uncertain.join(" and ")} settings could not be confirmed. Reconnect the keyboard and check its settings. ${String(error)}`);
    throw new Error(`The original trigger settings were restored. ${String(error)}`);
  }
  return updates.map(({ index: i }) => ({ row: Math.floor(i / COLS), col: i % COLS, actuation: settings(travel, rapid, i) }));
}

export async function readMad60PerformanceProfile(client: Client) {
  const travel = await readTable(client, TRAVEL);
  const rapid = await readTable(client, RAPID);
  return { keys: MAD60_LAYOUT.map(({ row, col }) => ({ row, col, ...settings(travel, rapid, row * COLS + col) })) };
}

type KeySnapshot = Required<Patch> & { row: number; col: number };
export function validateMad60PerformanceProfile(snapshot: unknown): { keys: KeySnapshot[] } {
  const data = snapshot as { keys?: KeySnapshot[] } | null;
  if (!Array.isArray(data?.keys) || data.keys.length !== MAD60_LAYOUT.length) {
    throw new RangeError("The MAD60 performance profile must contain all 61 keys.");
  }
  const seen = new Set<number>();
  const keys = data.keys.map(key => {
    if (!key || typeof key !== "object") throw new RangeError("Invalid MAD60 performance profile key.");
    const { row, col, mode, travel, rtPress, rtRelease } = key;
    const index = position(row, col);
    if (seen.has(index)) throw new RangeError("Duplicate key in MAD60 performance profile.");
    seen.add(index);
    validateSettings({ mode, travel, rtPress, rtRelease }, true);
    return { row, col, mode, travel, rtPress, rtRelease };
  });
  return { keys };
}

export async function restoreMad60PerformanceProfile(client: Client, snapshot: unknown) {
  const { keys } = validateMad60PerformanceProfile(snapshot);
  await writeSettings(client, keys.map(({ row, col, ...patch }) => ({ index: row * COLS + col, patch })));
}

async function setKey(client: Client, { layer, row, col, code }: { layer: number; row: number; col: number; code: number }) {
  checkLayer(layer);
  position(row, col);
  if (!Number.isInteger(code) || !choiceNames.has(code)) throw new RangeError("Unknown MAD60 key assignment.");
  const address = [0x04, layer, row, col];
  if (word(await read(client, address, 2), 0) !== code) {
    await client.madCommand([0x05, layer, row, col, code >> 8, code & 255]);
    if (word(await read(client, address, 2), 0) !== code) throw new Error("The MAD60 kept a different key assignment.");
  }
  return { row, col, code, label: keyLabel(code) };
}

export async function mad60KeysOp(client: Client, op: string, args: any): Promise<unknown> {
  switch (op) {
    case "keys": return readKeys(client, args?.layer ?? 0);
    case "switchMatrix": {
      // VIA protocol 9: bit 0 is column 0; each 14-column row is big endian.
      const bytes = await read(client, [2, 3], ROWS.length * 2);
      return ROWS.map((_, row) => word(bytes, row * 2));
    }
    case "travel": {
      const { row, col } = args;
      position(row, col);
      const mm = word(await read(client, [2, 0x96, 0x0a, row, col], 2), 0) / 100;
      const adc = word(await read(client, [2, 0x96, 0x09, row, col], 2), 0);
      return { row, col, mm, adc };
    }
    case "setActuation": {
      validateSettings(args?.patch);
      return writeSettings(client, selectedKeys(args?.keys).map(index => ({ index, patch: args.patch })));
    }
    case "setKey": return setKey(client, args);
    default: throw new Error(`Unknown MAD60 keyboard operation ${op}.`);
  }
}
