import { MAD60_LAYOUT, validateMad60PerformanceProfile } from "./keyboard-mad60-keys.ts";
import type { readMad60Profile } from "./keyboard-mad60-profile.ts";

type Profile = Awaited<ReturnType<typeof readMad60Profile>>;
type Client = { madCommand(bytes: number[]): Promise<Uint8Array> };
type Dict = Record<string, any>;
type Rgb = [number, number, number];
type Padding = { travel: number[]; rapid: number[][]; colours: Rgb[][]; shafts: number[] };
const B64 = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
const COMPONENT = "duck-bread-keyboard";
const physical = new Set(MAD60_LAYOUT.map(k => k.row * 14 + k.col));
function fail(label: string): never { throw new Error(`Invalid FGG keyboard profile: ${label}.`); }
function int(n: any, max: number, label: string) {
  if (!Number.isInteger(n) || n < 0 || n > max) fail(label);
  return n as number;
}
const byte = (n: any) => int(n, 255, "expected a byte");
function array<T>(v: any, length: number, f: (value: any, i: number) => T): T[] {
  if (!Array.isArray(v) || v.length !== length) fail(`expected ${length} entries`);
  return v.map(f);
}
function rgb(v: any): Rgb { return array(v, 3, byte) as Rgb; }
function base64(bytes: Uint8Array) {
  let out = "";
  for (let i = 0; i < bytes.length; i += 3) {
    const w = bytes[i] * 65536 + (bytes[i + 1] ?? 0) * 256 + (bytes[i + 2] ?? 0);
    out += B64[w >>> 18] + B64[(w >>> 12) & 63] + (i + 1 < bytes.length ? B64[(w >>> 6) & 63] : "=")
      + (i + 2 < bytes.length ? B64[w & 63] : "=");
  }
  return out;
}
function unbase64(s: unknown) {
  if (typeof s !== "string" || !s.length || s.length % 4 || !/^[A-Za-z0-9+/]+={0,2}$/.test(s)) fail("base64 encoding");
  const output = new Uint8Array(s.length / 4 * 3 - (s.endsWith("==") ? 2 : s.endsWith("=") ? 1 : 0));
  for (let i = 0, j = 0; i < s.length; i += 4, j += 3) {
    const bits = B64.indexOf(s[i]) * 262144 + B64.indexOf(s[i + 1]) * 4096
      + Math.max(0, B64.indexOf(s[i + 2])) * 64 + Math.max(0, B64.indexOf(s[i + 3]));
    output[j] = bits >>> 16; output[j + 1] = bits >>> 8; output[j + 2] = bits;
  }
  return JSON.parse(new TextDecoder().decode(output));
}
const pack = (value: unknown) => base64(new TextEncoder().encode(JSON.stringify(value)));

// The official export is decimal ASCII for a base64 UTF-8 JSON envelope.
// Each of its three fields is independently base64 encoded.
export function decodeMad60Fgg(text: unknown) {
  if (typeof text !== "string" || !text.length || text.length > 2_000_000) fail("file size");
  const chars = text.trim().split(",").map(s => {
    if (!/^\d{2,3}$/.test(s)) fail("decimal character");
    const char = String.fromCharCode(Number(s));
    if (char !== "=" && !B64.includes(char)) fail("decimal character");
    return char;
  });
  const env = unbase64(chars.join(""));
  if (unbase64(env.component) !== COMPONENT) fail("different FGG controller family");
  const name = unbase64(env.name), cache = unbase64(env.data);
  if (typeof name !== "string" || typeof cache?.name !== "string" || !cache.data || typeof cache.data !== "object") fail("profile cache");
  return { name: name as string, data: cache.data as Dict };
}
export function encodeMad60Fgg(name: string, data: Dict) {
  const encoded = pack({ name: pack(name), data: pack({ name, id: 1, data }), component: pack(COMPONENT) });
  return Array.from(encoded, ch => ch.charCodeAt(0)).join(",");
}

const chunks = <T>(a: T[], width: number) => Array.from({ length: Math.ceil(a.length / width) }, (_, i) => a.slice(i * width, (i + 1) * width));
const rowCol = (i: number) => ({ row: Math.floor(i / 14), col: i % 14 });
function records(v: any, allowedLengths: number[], label: string): any[] {
  if (!Array.isArray(v) || !v.every(Array.isArray)) fail(label);
  const all = v.flat();
  if (!allowedLengths.includes(all.length) || v.length !== Math.ceil(all.length / 14) ||
      v.some((r, i) => r.length !== Math.min(14, all.length - i * 14)) ||
      all.some((r, i) => r?.row !== Math.floor(i / 14) || r?.col !== i % 14)) fail(label);
  return all;
}
function macroEvents(raw: number[], slot: number) {
  const events = [];
  for (let i = 0; i < raw.length;) {
    const type = raw[i + 1], length = type >= 1 && type <= 3 ? 3 : 4;
    if (raw[i] !== 1 || !Number.isInteger(type) || type < 1 || type > 7 || i + length > raw.length) {
      throw new Error(`FGG cannot represent the text or unrecognized action in macro ${slot + 1}. Use the OpenMouse profile format.`);
    }
    events.push({ length, data: raw.slice(i, i + length) });
    i += length;
  }
  return events;
}
function slots(v: any, low: number, high: number, cb: (id: number, item: any) => void) {
  if (!v || Array.isArray(v) || typeof v !== "object") fail("advanced key bank");
  for (const [key, item] of Object.entries(v)) {
    const id = Number(key);
    if (String(id) !== key || !Number.isInteger(id) || id < low || id > high) fail("advanced slot index");
    cb(id, item);
  }
}
function packet(record: any, header: number[]) {
  const raw = array(record?.raw, 32, byte);
  if (!header.every((n, i) => n === raw[i])) fail("advanced slot report header");
  return raw;
}
function mm100(mm: any) {
  if (typeof mm !== "number" || !Number.isFinite(mm) || mm < 0 || Math.abs(mm * 100 - Math.round(mm * 100)) > 1e-6) fail("travel distance");
  return Math.round(mm * 100);
}
function requireTarget(p: Profile) {
  if (p.vid !== 0x373b || p.pid !== 0x105d || p.layers !== 4 || p.firmware[0] !== 1 || p.firmware[1] !== 6) {
    fail("this converter requires MAD60 373b:105d firmware 1.06");
  }
}

export function mad60FggToProfile(data: Dict, current: Profile): Profile {
  requireTarget(current);
  if (!["1.05", "1.06"].includes(data.protocolVersion?.version)) fail("unsupported source firmware");
  const p: Profile = JSON.parse(JSON.stringify(current));
  const maps = array(data.keyboardAction, 4, layer => array(layer, 5, (row, r) => array(row, 14, (key, c) => {
    const code = [byte(key?.keyClass), byte(key?.keyId)];
    if (!physical.has(r * 14 + c) && (code[0] || code[1])) fail("physical key geometry differs from MAD60");
    return code;
  })));
  p.keymap = maps.flat(3);
  const travel = records(data.togThs, [70, 72], "actuation matrix");
  const rapid = records(data.rtKeys, [70, 72], "rapid-trigger matrix");
  const shafts = records(data.mixAxles, [70, 92], "switch matrix");
  shafts.forEach(s => byte(s.keyType));
  p.performance = validateMad60PerformanceProfile({ keys: MAD60_LAYOUT.map(({ row, col }) => {
    const i = row * 14 + col, rt = rapid[i];
    return { row, col, travel: travel[i].apc, mode: rt.on, rtPress: rt.press, rtRelease: rt.release };
  }) });
  const colours = array(data.customLamplight, 5, row => {
    if (!Array.isArray(row) || ![14, 16].includes(row.length)) fail("colour matrix");
    return row.map(rgb);
  });
  p.settings.colours = MAD60_LAYOUT.map(k => colours[k.row][k.col]);
  const light = data.lightInfo, features = data.feature;
  p.settings.light = { effect: byte(light?.effect), speed: byte(light?.speed), brightness: int(light?.brightness, 210, "brightness"),
    rgb: rgb([light?.color?.r, light?.color?.g, light?.color?.b]) };
  const flag = (n: any) => !!int(n, 1, "input flag");
  p.settings.input = { wasd: flag(features?.wasdSwitch), mac: flag(features?.macSwitch),
    winLock: flag(features?.winLock), sixKey: !flag(features?.nKroSwitch), falseTouch: flag(data.bottomOptimizeSwitch ?? 0) };
  p.settings.deadZone = { top: mm100(data.deadBand?.top), bottom: mm100(data.deadBand?.bottom) };
  const flags = current.settings.vendorFlags;
  if (int(features?.rgbArea, 1, "RGB area") !== (flags?.rgbArea ?? 0) ||
      int(data.gameModeSwitch?.mode ?? 0, 1, "game mode") !== (flags?.gameMode ?? 0)) {
    fail("profile requests a different firmware-controlled RGB area or game mode");
  }
  p.macros = array(data.macroList, 16, (events, i) => {
    if (!Array.isArray(events) || events.length > 16384) fail("macro events");
    return events.flatMap(event => {
      const size = int(event?.length, 4, "macro event size");
      const bytes = array(event.data, size, byte);
      if (!size || bytes.includes(0) || macroEvents(bytes, i).length !== 1) fail("macro event");
      return bytes;
    });
  });
  const advanced = data.advancedAction;
  slots(advanced?.tapDanceActions, 0, 39, (id, record) => {
    const raw = packet(record, [0xfe, 0x0d, 1, id]);
    p.advanced[id < 20 ? "mt" : "tgl"][id % 20] = raw.slice(4, 10);
  });
  slots(advanced?.dksActions, 5, 24, (id, parts) => {
    p.advanced.dks[id - 5] = array(parts, 4, action => {
      const bytes = array(action?.raw, 4, byte);
      if (action.offset !== 0) fail("DKS action offset");
      return bytes;
    }).flat();
  });
  slots(advanced?.rsActions, 0, 19, (id, record) => {
    const raw = packet(record, [2, 0x96, 0x20, 0, 0, 1]);
    if (![id, id + 26].includes(raw[6])) fail("paired-key slot address");
    const r = raw.slice(7, 18);
    if (r[0] !== 0) {
      if (r[0] > 9 || r[4] > 1 || r[5] > 1 || r[10] >= 4 ||
          !MAD60_LAYOUT.some(k => k.row === r[6] && k.col === r[7]) ||
          !MAD60_LAYOUT.some(k => k.row === r[8] && k.col === r[9]) ||
          (r[6] === r[8] && r[7] === r[9])) fail("invalid opposing-key assignment");
    }
    p.advanced.pair[id] = r;
  });
  return p;
}

function paddedFrame(prefix: number[], data: number[]) {
  const raw = new Uint8Array(32);
  raw.set(prefix); raw.set(data, prefix.length);
  return { raw: Array.from(raw) };
}
export function mad60ProfileToFgg(p: Profile, hardware: Padding): Dict {
  requireTarget(p);
  const input = p.settings.input, light = p.settings.light;
  const keys = chunks(p.keymap, 2).map(([keyClass, keyId]) => ({ keyClass, keyId }));
  const tapDanceActions: Dict = {}, dksActions: Dict = {}, rsActions: Dict = {};
  for (const { keyClass, keyId } of keys) {
    if (keyClass === 0x57 && keyId < 40) tapDanceActions[keyId] = paddedFrame([0xfe, 0x0d, 1, keyId], p.advanced[keyId < 20 ? "mt" : "tgl"][keyId % 20]);
    if (keyClass === 0x7e && keyId >= 5 && keyId <= 24) dksActions[keyId] = chunks(p.advanced.dks[keyId - 5], 4).map(raw => ({ raw, offset: 0 }));
  }
  p.advanced.pair.forEach((r, id) => { rsActions[id] = paddedFrame([2, 0x96, 0x20, 0, 0, 1, id], r); });
  const flags = p.settings.vendorFlags;
  return {
    protocolVersion: { version: "1.06" }, bottomOptimizeSwitch: +input.falseTouch,
    feature: { rgbArea: flags?.rgbArea ?? 0, wasdSwitch: +input.wasd, macSwitch: +input.mac, winLock: +input.winLock, nKroSwitch: +!input.sixKey },
    gameModeSwitch: { mode: flags?.gameMode ?? 0 }, deadBand: { top: p.settings.deadZone.top / 100, bottom: p.settings.deadZone.bottom / 100 },
    lightInfo: { effect: light.effect, speed: light.speed, brightness: light.brightness, color: { r: light.rgb[0], g: light.rgb[1], b: light.rgb[2] } },
    customLamplight: hardware.colours, mixAxles: chunks(hardware.shafts.map((keyType, i) => ({ ...rowCol(i), keyType })), 14),
    togThs: chunks(hardware.travel.map((n, i) => ({ ...rowCol(i), apc: n / 100 })), 14),
    rtKeys: chunks(hardware.rapid.map(([on, release, press], i) => ({ ...rowCol(i), on, release: release / 100, press: press / 100 })), 14),
    keyboardAction: chunks(chunks(keys, 14), 5), macroList: p.macros.map(macroEvents),
    advancedAction: { tapDanceActions, dksActions, rsActions },
  };
}

// FGG saves complete transfer pages, including the final packet's padding.
// Reading them also preserves unused matrix cells and fixed shaft metadata.
async function fggHardwareTables(client: Client): Promise<Padding> {
  async function page(request: number[]) {
    const reply = await client.madCommand(request);
    if (reply.length !== 32 || !request.every((v, i) => v === reply[i])) fail("unexpected hardware table response");
    return Array.from(reply.slice(request.length));
  }
  const travel: number[] = [], rapid: number[][] = [], shafts: number[] = [], colours: Rgb[][] = [];
  for (let i = 0; i < 70; i += 12) {
    const data = await page([2, 0x96, 13, 0, 0, 0, i, 12]);
    for (const [hi, lo] of chunks(data, 2)) travel.push(hi * 256 + lo);
  }
  for (let i = 0; i < 70; i += 4) {
    const data = await page([2, 0x96, 14, 0, 0, 0, i, 4]);
    for (const [on, hi, lo, h, l] of chunks(data.slice(0, 20), 5)) rapid.push([on, hi * 256 + lo, h * 256 + l]);
  }
  for (let i = 0; i < 70; i += 23) shafts.push(...await page([2, 0x96, 16, 0, 0, 4, 0, i, 23]));
  for (let row = 0; row < 5; row++) {
    const bytes = [];
    for (const col of [0, 8]) bytes.push(...(await page([8, 0x45, row, col, 8])).slice(0, 24));
    colours.push(chunks(bytes, 3) as Rgb[]);
  }
  return { travel, rapid, shafts, colours };
}
export async function exportMad60Fgg(client: Client, name = "MAD60") {
  const { readMad60Profile } = await import("./keyboard-mad60-profile.ts");
  const current = await readMad60Profile(client);
  return encodeMad60Fgg(name, mad60ProfileToFgg(current, await fggHardwareTables(client)));
}
export async function importMad60Fgg(client: Client, text: unknown) {
  const { data } = decodeMad60Fgg(text);
  const { readMad60Profile, restoreMad60Profile } = await import("./keyboard-mad60-profile.ts");
  const current = await readMad60Profile(client);
  const wanted = mad60FggToProfile(data, current);
  await restoreMad60Profile(client, JSON.stringify(wanted));
}
