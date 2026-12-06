import { MAD60_LAYOUT } from "./keyboard-mad60-keys";
import type { AtkKeyboardState } from "@openmouse/keyboard-protocol/drivers/atk/hid";

// FGG HUB's DuckBread configuration for MAD 60 Limit (373b:105d).
// This firmware uses row/column colour runs and hundredths of a millimetre.
interface Client { madCommand(bytes: number[]): Promise<Uint8Array> }
type Rgb = [number, number, number];
type Light = { effect: number; speed: number; brightness: number; rgb: Rgb };
const COLUMNS = 14;
const MAX_BRIGHTNESS = 210;
const effects = [
  [1, "Custom", false, false], [2, "Steady", false, true], [3, "Focus", false, true],
  [4, "Vertical gradient", false, true], [5, "Horizontal gradient", false, true],
  [6, "Breathing", true, true], [7, "Ribbon 1", true, true], [8, "Ribbon 2", true, true],
  [9, "Rotating band 1", true, true], [11, "Rotating band 2", true, true],
  [13, "Spectrum cycle", true, false], [19, "Swirl 1", true, false], [23, "Swirl 2", true, false],
  [25, "Christmas", false, false], [26, "Spectrum breathing", true, true], [28, "Spectrum flow", true, true],
  [30, "Digital rain", false, false], [31, "Reactive glow", true, true],
  [36, "Cross", true, true], [39, "Fingertip rainbow", true, false],
] as const;
const presets = effects.map(([value, name, speed, colour]) => ({ value, name, speed, colour }));
const slots = new Set(MAD60_LAYOUT.map(({ row, col }) => row * COLUMNS + col));
const inRange = (n: unknown, min: number, max: number): n is number =>
  typeof n === "number" && Number.isInteger(n) && n >= min && n <= max;
const isRgb = (rgb: unknown): rgb is Rgb =>
  Array.isArray(rgb) && rgb.length === 3 && rgb.every(n => inRange(n, 0, 255));
const same = (left: ArrayLike<number>, right: ArrayLike<number>) =>
  left.length === right.length && Array.from(left).every((value, i) => value === right[i]);

async function report(client: Client, request: number[], prefix = request.length) {
  const response = await client.madCommand(request);
  if (response.length !== 32 || !same(response.slice(0, prefix), request.slice(0, prefix))) {
    throw new Error("The MAD60 answered a different request.");
  }
  return response;
}

async function readLight(client: Client): Promise<Light> {
  const data = await report(client, [8, 0x41]);
  return { effect: data[2], speed: data[4], rgb: [data[5], data[6], data[7]], brightness: data[8] };
}

function describeLight(light: Light, onEffect = 2) {
  const known = presets.some(p => p.value === light.effect);
  return {
    on: light.effect !== 0, effect: light.effect || onEffect,
    brightness: light.brightness, brightnessMin: 1, brightnessMax: MAX_BRIGHTNESS, brightnessStep: 1,
    speed: light.speed, speedMin: 1, speedMax: 255,
    direction: 0, rainbow: false, multiColour: false, saveColours: true, rgb: light.rgb,
    effects: known || light.effect === 0 ? presets : [
      ...presets, { value: light.effect, name: `Firmware effect ${light.effect}`, speed: false, colour: false },
    ],
  };
}

async function ensureLightsWritable(client: Client) {
  const feature = await report(client, [2, 0x96, 0x11]);
  if (feature[3] === 1) throw new Error("The MAD60 has locked its built-in lighting controls.");
}

async function writeLight(client: Client, light: Light) {
  await report(client, [7, 0x41, light.effect, 0, light.speed, ...light.rgb, light.brightness], 2);
  const confirmed = await readLight(client);
  if (light.effect !== confirmed.effect || light.speed !== confirmed.speed ||
      light.brightness !== confirmed.brightness || !same(light.rgb, confirmed.rgb)) {
    throw new Error("The MAD60 did not confirm the requested backlight settings.");
  }
  return confirmed;
}

async function setLight(client: Client, wanted: any) {
  if (!wanted || !isRgb(wanted.rgb) || typeof wanted.on !== "boolean" || !inRange(wanted.effect, 1, 255)
      || !inRange(wanted.brightness, 0, MAX_BRIGHTNESS) || !inRange(wanted.speed, 0, 255)) {
    throw new RangeError("Invalid MAD60 lighting settings.");
  }
  await ensureLightsWritable(client);
  const current = await readLight(client);
  const preset = presets.find(p => p.value === wanted.effect);
  if (!preset && wanted.effect !== current.effect) throw new RangeError("Unknown MAD60 lighting effect.");
  const light: Light = {
    effect: wanted.on ? wanted.effect : 0,
    brightness: wanted.brightness === current.brightness ? current.brightness : Math.max(1, wanted.brightness),
    speed: preset?.speed ? Math.max(1, wanted.speed) : current.speed,
    rgb: preset?.colour ? wanted.rgb : current.rgb,
  };
  return describeLight(await writeLight(client, light), wanted.effect);
}

async function readColours(client: Client, row: number, col: number, count: number) {
  const data = await report(client, [8, 0x45, row, col, count]);
  return Array.from(data.slice(5, 5 + count * 3));
}

async function readPhysicalColours(client: Client): Promise<Rgb[]> {
  const rows: number[][] = [];
  for (let row = 0; row < 5; row++) {
    rows.push([...await readColours(client, row, 0, 8), ...await readColours(client, row, 8, COLUMNS - 8)]);
  }
  return MAD60_LAYOUT.map(({ row, col }) => rows[row].slice(col * 3, col * 3 + 3) as Rgb);
}

async function colourBoard(client: Client) {
  const colours = await readPhysicalColours(client);
  return {
    layer: 0, layers: 1, width: Math.max(...MAD60_LAYOUT.map(k => k.x + k.w)), categories: [],
    keys: MAD60_LAYOUT.map(({ row, col, x, y, w, label }, index) => ({
      row, col: row * COLUMNS + col, x, y, w, label, colour: colours[index],
    })),
  };
}

type Run = { row: number; col: number; count: number };
function colourRuns(ids: number[]) {
  const runs: Run[] = [];
  for (const id of ids) {
    const row = Math.floor(id / COLUMNS), col = id % COLUMNS, last = runs[runs.length - 1];
    if (last && last.row === row && last.col + last.count === col && last.count < 8) last.count++;
    else runs.push({ row, col, count: 1 });
  }
  return runs;
}

async function writeRun(client: Client, run: Run, colours: number[]) {
  await report(client, [7, 0x42, run.row, run.col, run.count, ...colours], 2);
  if (!same(await readColours(client, run.row, run.col, run.count), colours)) {
    throw new Error("The MAD60 did not confirm the per-key colours.");
  }
}

async function paint(client: Client, args: any) {
  if (!isRgb(args?.rgb) || !Array.isArray(args.keys) || !args.keys.length ||
      !args.keys.every((id: unknown) => typeof id === "number" && slots.has(id))) {
    throw new RangeError("Select physical MAD60 keys and a valid colour.");
  }
  const ids = [...new Set<number>(args.keys)].sort((a, b) => a - b);
  await ensureLightsWritable(client);
  const light = await readLight(client);
  const changed: { run: Run; colours: number[] }[] = [];
  let switching = false;
  try {
    for (const run of colourRuns(ids)) {
      const original = await readColours(client, run.row, run.col, run.count);
      const replacement = Array.from({ length: run.count }, () => args.rgb as Rgb).flat();
      if (same(original, replacement)) continue;
      changed.push({ run, colours: original });
      await writeRun(client, run, replacement);
    }
    switching = light.effect !== 1;
    const custom = switching ? await writeLight(client, { ...light, effect: 1 }) : light;
    return { keys: ids.map(col => ({ col, colour: args.rgb })), lights: describeLight(custom) };
  } catch (error) {
    // Even a missing acknowledgement can follow a successful write.
    let incomplete = false;
    for (const { run, colours } of changed.reverse()) {
      try { await writeRun(client, run, colours); } catch { incomplete = true; }
    }
    if (switching) {
      try { await writeLight(client, light); } catch { incomplete = true; }
    }
    if (incomplete) throw new Error("The MAD60 stopped confirming changes. Reconnect to read its current colours.");
    throw error;
  }
}

export async function mad60LightingOp(client: Client, op: string, args: unknown): Promise<unknown> {
  switch (op) {
    case "lighting": return describeLight(await readLight(client));
    case "setLighting": return setLight(client, args);
    case "keyColours": return colourBoard(client);
    case "setKeyColours": return paint(client, args);
    case "saveColours":
      await ensureLightsWritable(client);
      await report(client, [3, 0x96, 0x12]);
      return true;
    default: throw new Error("Unknown MAD60 lighting operation.");
  }
}

const switches = [
  { id: "wasd", label: "Swap WASD and arrow keys", field: "exchangeWasd", byte: 4 },
  { id: "mac", label: "Mac layout", field: "macMode", byte: 5 },
  { id: "winLock", label: "Lock the Windows key", field: "winLock", byte: 6 },
  { id: "sixKey", label: "Six-key rollover", field: "nkro", byte: 7 },
] as const;
const prefix = "mad60.";
const stem = (action: string) => action.replace(/^control:/, "");
const settingIds = new Set(["falseTouch", "deadTop", "deadBottom", ...switches.map(s => s.id)].map(id => prefix + id));
export const isMad60Setting = (action: string) => settingIds.has(stem(action));
const toggle = (id: string, label: string, current: boolean) => ({ id: prefix + id, label, kind: "toggle", current });
const zoneControl = (id: string, label: string, current: number) =>
  ({ id: prefix + id, label, kind: "number", min: 0, max: 1, step: 0.02, decimals: 2, unit: "mm", current });

function zoneSteps(frame: Uint8Array, offset: number) { return (frame[offset] << 8) | frame[offset + 1]; }

export async function mad60Sections(client: Client, status: { atk?: AtkKeyboardState }) {
  const state = status.atk;
  if (!state) return [];
  const input = state.feature ? switches.flatMap(s => {
    const field = state.feature![s.field];
    return field === 0 || field === 1 ? [toggle(s.id, s.label, s.id === "sixKey" ? field === 0 : field === 1)] : [];
  }) : [];
  const protection = state.bottomOptimize == null ? [] :
    [toggle("falseTouch", "False touch prevention", state.bottomOptimize)];
  const zones = [];
  if (state.deadZone) {
    // The ATK package uses a different distance unit for this report.
    const raw = await report(client, [2, 0x96, 0x0b]);
    for (const [id, label, offset] of [["deadTop", "Top dead zone", 3], ["deadBottom", "Bottom dead zone", 5]] as const) {
      const steps = zoneSteps(raw, offset);
      if (steps <= 100) zones.push(zoneControl(id, label, steps / 100));
    }
  }
  return [
    { title: "Input", controls: input },
    { title: "Trigger protection", controls: [...protection, ...zones] },
  ].filter(section => section.controls.length);
}

export async function mad60Write(client: Client, control: string, value: unknown) {
  if (!isMad60Setting(control)) throw new Error("Unknown MAD60 setting.");
  const id = stem(control).slice(prefix.length);
  if (id === "deadTop" || id === "deadBottom") {
    const steps = typeof value === "number" ? Math.round(value * 100) : NaN;
    if (!inRange(steps, 0, 100) || steps % 2 !== 0 || Math.abs((value as number) * 100 - steps) > 1e-7) {
      throw new RangeError("Choose a dead zone between 0 and 1 mm in steps of 0.02 mm.");
    }
    const current = await report(client, [2, 0x96, 0x0b]);
    const fields = Array.from(current.slice(3, 7)), pos = id === "deadTop" ? 0 : 2;
    fields[pos] = 0; fields[pos + 1] = steps;
    await report(client, [3, 0x96, 0x0b, ...fields], 3);
    if (!same((await report(client, [2, 0x96, 0x0b])).slice(3, 7), fields)) {
      throw new Error("The MAD60 did not confirm its dead zones.");
    }
    return;
  }
  if (typeof value !== "boolean") throw new RangeError("This MAD60 setting requires an on/off value.");
  if (id === "falseTouch") {
    await report(client, [3, 0x96, 0x1d, Number(value)], 3);
    if ((await report(client, [2, 0x96, 0x1d]))[3] !== Number(value)) {
      throw new Error("The MAD60 did not confirm false touch prevention.");
    }
    return;
  }
  const field = switches.find(s => s.id === id)!;
  const current = await report(client, [2, 0x96, 0x11]);
  const fields = Array.from(current.slice(3, 8));
  fields[field.byte - 3] = Number(id === "sixKey" ? !value : value);
  await report(client, [3, 0x96, 0x11, ...fields], 3);
  if (!same((await report(client, [2, 0x96, 0x11])).slice(3, 8), fields)) {
    throw new Error("The MAD60 did not confirm its input settings.");
  }
}

interface SettingsProfile {
  light: Light;
  colours: Rgb[];
  input: { wasd: boolean; mac: boolean; winLock: boolean; sixKey: boolean; falseTouch: boolean };
  // Recorded by FGG profiles, although this model has no editor for either flag.
  vendorFlags?: { rgbArea: number; gameMode: number };
  // Exact firmware hundredths, including factory values between two slider positions.
  deadZone: { top: number; bottom: number };
}

export function validateMad60SettingsProfile(snapshot: unknown): asserts snapshot is SettingsProfile {
  const p = snapshot as Partial<SettingsProfile> | null;
  if (!p?.light || !inRange(p.light.effect, 0, 255) ||
      (p.light.effect !== 0 && !presets.some(v => v.value === p.light!.effect)) ||
      !inRange(p.light.speed, 0, 255) || !inRange(p.light.brightness, 0, MAX_BRIGHTNESS) ||
      !isRgb(p.light.rgb) || !Array.isArray(p.colours) || p.colours.length !== MAD60_LAYOUT.length ||
      !p.colours.every(isRgb) || !p.input || !switches.every(s => typeof p.input![s.id] === "boolean") ||
      typeof p.input.falseTouch !== "boolean" || (p.vendorFlags !== undefined &&
        (!p.vendorFlags || !inRange(p.vendorFlags.rgbArea, 0, 255) || !inRange(p.vendorFlags.gameMode, 0, 255))) || !p.deadZone ||
      !inRange(p.deadZone.top, 0, 100) || !inRange(p.deadZone.bottom, 0, 100)) {
    throw new RangeError("Invalid MAD60 lighting or input profile.");
  }
}

export async function readMad60SettingsProfile(client: Client): Promise<SettingsProfile> {
  const feature = await report(client, [2, 0x96, 0x11]);
  const falseTouch = (await report(client, [2, 0x96, 0x1d]))[3];
  if (!switches.every(s => feature[s.byte] <= 1) || falseTouch > 1) throw new Error("Unrecognized MAD60 input settings.");
  const dead = await report(client, [2, 0x96, 0x0b]);
  const snapshot = {
    light: await readLight(client), colours: await readPhysicalColours(client),
    input: { wasd: !!feature[4], mac: !!feature[5], winLock: !!feature[6], sixKey: !feature[7], falseTouch: !!falseTouch },
    vendorFlags: { rgbArea: feature[3], gameMode: (await report(client, [2, 0x96, 0x1e]))[3] },
    deadZone: { top: zoneSteps(dead, 3), bottom: zoneSteps(dead, 5) },
  };
  validateMad60SettingsProfile(snapshot);
  return snapshot;
}

export async function restoreMad60SettingsProfile(client: Client, snapshot: unknown) {
  validateMad60SettingsProfile(snapshot);
  const current = await readMad60SettingsProfile(client);
  if (snapshot.vendorFlags && (snapshot.vendorFlags.rgbArea !== current.vendorFlags?.rgbArea ||
      snapshot.vendorFlags.gameMode !== current.vendorFlags?.gameMode)) {
    throw new Error("The profile uses a different RGB control mode or competitive mode from this MAD60.");
  }
  const changedColours = new Map<number, Rgb>();
  for (const [index, key] of MAD60_LAYOUT.entries()) {
    if (!same(current.colours[index], snapshot.colours[index])) changedColours.set(key.row * COLUMNS + key.col, snapshot.colours[index]);
  }
  const lightChanged = snapshot.light.effect !== current.light.effect || snapshot.light.brightness !== current.light.brightness ||
    snapshot.light.speed !== current.light.speed || !same(snapshot.light.rgb, current.light.rgb);
  if (changedColours.size || lightChanged) await ensureLightsWritable(client);
  if (changedColours.size) {
    for (const run of colourRuns([...changedColours.keys()])) {
      const first = run.row * COLUMNS + run.col;
      const rgb = Array.from({ length: run.count }, (_, i) => changedColours.get(first + i)!).flat();
      await writeRun(client, run, rgb);
    }
  }
  if (lightChanged) await writeLight(client, snapshot.light);
  if (snapshot.deadZone.top !== current.deadZone.top || snapshot.deadZone.bottom !== current.deadZone.bottom) {
    const fields = [0, snapshot.deadZone.top, 0, snapshot.deadZone.bottom];
    await report(client, [3, 0x96, 0x0b, ...fields], 3);
    if (!same((await report(client, [2, 0x96, 0x0b])).slice(3, 7), fields)) {
      throw new Error("The MAD60 did not confirm its dead zones.");
    }
  }
  for (const id of ["wasd", "mac", "winLock", "sixKey", "falseTouch"] as const) {
    if (snapshot.input[id] !== current.input[id]) await mad60Write(client, prefix + id, snapshot.input[id]);
  }
}
