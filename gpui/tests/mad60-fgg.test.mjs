import test from "node:test";
import assert from "node:assert/strict";
import { MAD60_LAYOUT } from "../js/keyboard-mad60-keys.ts";
import { decodeMad60Fgg, encodeMad60Fgg, mad60FggToProfile, mad60ProfileToFgg } from "../js/keyboard-mad60-fgg.ts";

const list = (n, fn) => Array.from({ length: n }, (_, i) => fn(i));
function sample() {
  const advanced = Object.fromEntries(Object.entries({ pair: 11, mt: 6, tgl: 6, dks: 16 })
    .map(([bank, width]) => [bank, list(20, () => Array(width).fill(0))]));
  advanced.mt[1] = [0, 4, 0, 0xe1, 0, 150];
  advanced.dks[2] = [0, 1, 0, 4, 0, 2, 0, 9, 0, 4, 0, 11, 0, 8, 0, 12];
  const keymap = Array(560).fill(0);
  for (const {row, col, standard} of MAD60_LAYOUT) keymap.splice((row * 14 + col) * 2, 2, standard >> 8, standard & 255);
  keymap.splice(140, 4, 0x57, 1, 0x7e, 7);
  const macros = list(16, () => []);
  macros[3] = [1, 2, 4, 1, 4, 101, 1, 1, 3, 4];
  const hardware = {
    travel: Array(72).fill(115), rapid: list(72, () => [1, 20, 30]),
    colours: list(5, row => list(16, col => [row, col, 128])), shafts: Array(92).fill(6),
  };
  const p = { format: "openmouse.mad60.v1", vid: 0x373b, pid: 0x105d, firmware: [1, 6], layers: 4,
    keymap, macros, advanced, performance: { keys: MAD60_LAYOUT.map(({row, col}) => ({row, col,
      mode: 1, travel: 1.15, rtPress: 0.30, rtRelease: 0.20})) },
    settings: { light: { effect: 19, speed: 127, brightness: 130, rgb: [150, 20, 16] },
      colours: MAD60_LAYOUT.map(k => hardware.colours[k.row][k.col]),
      input: { wasd: true, mac: false, winLock: true, sixKey: false, falseTouch: true },
      vendorFlags: {rgbArea: 0, gameMode: 0}, deadZone: {top: 16, bottom: 18} },
  };
  return { p, hardware, data: mad60ProfileToFgg(p, hardware) };
}

test("native FGG export matches the vendor envelope and record layout", () => {
  const { data } = sample();
  const text = encodeMad60Fgg("Синяя клавиатура", data);
  const unpack = s => JSON.parse(Buffer.from(s, "base64").toString("utf8"));
  const envelope = unpack(Buffer.from(text.split(",").map(Number)).toString("ascii"));
  const cache = unpack(envelope.data);
  assert.equal(unpack(envelope.component), "duck-bread-keyboard");
  assert.equal(unpack(envelope.name), "Синяя клавиатура");
  assert.equal(cache.data.togThs.flat().length, 72);
  assert.equal(cache.data.mixAxles.flat().length, 92);
  assert.deepEqual(cache.data.customLamplight.map(row => row.length), [16,16,16,16,16]);
  assert.deepEqual(cache.data.advancedAction.dksActions[7][0], { raw: [0,1,0,4], offset: 0 });
  assert.deepEqual(cache.data.advancedAction.tapDanceActions[1].raw.slice(0, 10), [254,13,1,1,0,4,0,225,0,150]);
  assert.deepEqual(cache.data.macroList[3][1], { length: 4, data: [1,4,101,1] });
  assert.deepEqual(decodeMad60Fgg(text), { name: "Синяя клавиатура", data });
});

test("FGG import overlays all documented physical settings and preserves unreferenced advanced slots", () => {
  const { p, data } = sample();
  const current = structuredClone(p);
  current.performance.keys[0].travel = 0.5;
  current.settings.light.brightness = 70;
  current.macros[3] = [];
  current.keymap.fill(0);
  current.advanced.dks[2].fill(0);
  current.advanced.mt[1].fill(0);
  assert.deepEqual(mad60FggToProfile(data, current), p);
  current.advanced.mt[3][0] = 1;
  assert.equal(mad60FggToProfile(data, current).advanced.mt[3][0], 1);
});

test("malformed slots, matrix mismatch, unintended firmware feature changes and unsupported macro events are rejected", () => {
  for (const change of [
    x => { x.protocolVersion.version = "2.01"; },
    x => { x.keyboardAction[0][0].pop(); },
    x => { x.keyboardAction[0][2][12].keyId = 4; },
    x => { x.rtKeys[1][1].on = 2; },
    x => { x.macroList[0] = [{ length: 3, data: [1,2,0] }]; },
    x => { x.advancedAction.rsActions[1].raw[6] = 3; },
    x => { x.advancedAction.tapDanceActions[1].raw[3] = 5; },
    x => { x.gameModeSwitch.mode = 1; },
    x => { x.togThs[0][2].col = 1; },
  ]) {
    const { p, data } = sample();
    change(data);
    assert.throws(() => mad60FggToProfile(data, p));
  }
  const {p, hardware} = sample();
  p.macros[0] = [65,66];
  assert.throws(() => mad60ProfileToFgg(p, hardware), /macro 1/);
  assert.throws(() => decodeMad60Fgg("77,574,1"));
});
