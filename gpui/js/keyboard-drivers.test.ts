import assert from "node:assert/strict";
import test from "node:test";

import { SUPPORTED_HID_FILTERS } from "@openmouse/keyboard-protocol/drivers/vendors";
import { KEYCHRON_HE_PRODUCT_IDS, KEYCHRON_VENDOR_ID } from "@openmouse/keyboard-protocol/keychron";
import { STEELSERIES_KEYBOARD_PRODUCT_IDS, STEELSERIES_VENDOR_ID, STEELSERIES_APEX_PRO_2023_SLOTS } from "@openmouse/keyboard-protocol/steelseries";
import { WOOTING_VENDOR_ID, WOOTING_CONFIG_USAGE_PAGE_STANDARD } from "@openmouse/keyboard-protocol/wooting";

import { aulaLightingSections, aulaOp } from "./keyboard-aula";
import { keychronOp, travelBounds } from "./keyboard-keychron";
import { isMad60 } from "./keyboard-mad60-device";
import { MAD60_LAYOUT, mad60KeysOp } from "./keyboard-mad60-keys";
import { steelseriesOp, writeSteelseriesKeyboard } from "./keyboard-steelseries";
import { wootingOp, wootingSections, writeWootingKeyboard } from "./keyboard-wooting";
import { describeKeyboard, listKeyboards, writeKeyboard } from "./keyboards";
import { candidatesForDevice } from "./native-hid/brands";

test("HERO via USB or receiver, Wooting, Keychron and Apex Pro use the keyboard driver without opening a device", async () => {
  const boards: [string, number, number, number?][] = [
    ["AULA", 0x372e, 0x103e],
    ["AULA", 0x372e, 0x106c],
    ["Wooting", WOOTING_VENDOR_ID, 0x1300, WOOTING_CONFIG_USAGE_PAGE_STANDARD],
    ["Keychron", KEYCHRON_VENDOR_ID, KEYCHRON_HE_PRODUCT_IDS[0]!],
    ["SteelSeries", STEELSERIES_VENDOR_ID, STEELSERIES_KEYBOARD_PRODUCT_IDS[0]!],
  ];
  const interfaces = boards.map(([brand, vendorId, productId, page]) => {
    const filter = SUPPORTED_HID_FILTERS.find(f => f.vendorId === vendorId
      && (f.productId === undefined || f.productId === productId) && (page === undefined || f.usagePage === page));
    assert.ok(filter, brand);
    const usage = (usagePage: number, usage: number) => ({
      usagePage, usage, children: [], inputReports: [], outputReports: [], featureReports: [],
    });
    return {
      key: vendorId.toString(16) + ":" + productId.toString(16), vendorId, productId, productString: brand, manufacturerString: "",
      collections: [usage(0xff00, 1), usage(filter.usagePage!, filter.usage!)],
    };
  });
  const previous = (globalThis as any).__host;
  (globalThis as any).__host = {
    invoke: async (command: string) => {
      if (command === "hid_vendors_with_usage") return "[]";
      assert.equal(command, "hid_list_interfaces");
      return JSON.stringify(interfaces);
    },
  };
  try {
    for (const info of interfaces) assert.equal(candidatesForDevice(info as any).length, 0, info.productString);
    const listed = await listKeyboards(new Set(), new Map());
    assert.deepEqual(listed.map(k => k.brands[0]), boards.map(([brand]) => brand));
    assert.ok(listed.every(k => k.kind === "keyboard"));
    await assert.rejects(writeKeyboard({ vendorId: 0x046d, productId: 0xc541 } as any, "pollingRate", 1000), /read-only/);
  } finally {
    if (previous === undefined) delete (globalThis as any).__host;
    else (globalThis as any).__host = previous;
  }
});

test("only the HERO family receives its custom editor, while the MAD60 retains its own tabs", () => {
  const features = (brand: string, status: object) => describeKeyboard("test", brand, status).status.keyboardFeatures;
  assert.equal(features("AULA", { aulaF99Pro: {} }), null);
  assert.equal(features("AULA", { aulaHfd: {} }), null);
  assert.deepEqual(features("AULA", { aula: {} }), { actuation: true, remap: true, lighting: true });
  assert.equal(isMad60({ vendorId: 0x373b, productId: 0x105d }), true);
  assert.deepEqual(features("MADLIONS", {}), { actuation: true, remap: true, lighting: true, noSave: true });
  assert.equal(describeKeyboard("test", "Logitech", { logitech: { battery: { percent: 75, status: "charging" } } }).status.batteryPercent, 75);
});

test("MAD60 previews use physical matrix positions and hundredths of a millimetre", async () => {
  const client = {
    madCommand: async (request: number[]) => {
      if (request.length === 2) {
        assert.deepEqual(request, [2, 3]);
        return Uint8Array.from([...request, 0, 0, 0, 4, 0, 0, 0, 0, 0, 64]);
      }
      const response = request[2] === 0x0a ? [0, 142] : [4, 0];
      return Uint8Array.from([...request, ...response]);
    },
  };
  const rows = await mad60KeysOp(client, "switchMatrix", {}) as number[];
  assert.equal(MAD60_LAYOUT.length, 61);
  const pressed = MAD60_LAYOUT.filter(k => (rows[k.row]! & (1 << k.col)) !== 0);
  assert.deepEqual(pressed.map(k => k.standard), [0x1a, 0x2c]);
  assert.deepEqual(await mad60KeysOp(client, "travel", { row: 1, col: 2 }), { row: 1, col: 2, mm: 1.42, adc: 1024 });
  await assert.rejects(mad60KeysOp(client, "travel", { row: 4, col: 4 }), /physical MAD60/);
});

test("AULA exposes 68 physical positions for both actuation and RGB, plus side lighting", async () => {
  const empty = async () => [];
  const status = { aula: { systemMode: "Windows", sideLighting: { mode: 1, colorful: true, brightness: 2, speed: 1 } } };
  const client = {
    readStatus: async () => status, readKeymap: empty, readKeyTravel: empty,
    readRapidTrigger: empty, readDeadzone: empty, readPerKeyRgb: empty,
  };
  const keys = await aulaOp(client, "keys", { layer: 0 }) as any;
  const lights = await aulaOp(client, "keyColours", {}) as any;
  assert.equal(keys.keys.length, 68);
  assert.deepEqual(keys.keys.map((k: any) => k.col), lights.keys.map((k: any) => k.col));
  assert.equal(aulaLightingSections(status)[0]?.controls.length, 4);
  await assert.rejects(aulaOp(client, "setActuation", { keys: [[1, 255]], patch: { travel: 1 } }), /can't be set/);
});

test("Keychron protects layer access and refuses unsupported v5 writes before sending a command", async () => {
  let writes = 0;
  const state = { rows: 1, cols: 1, heVersion: 5, unit: 0.001, travel: { min: 0.1, max: 3.7, deadzone: 0.3 } };
  assert.deepEqual(travelBounds(state), { min: 0.1, max: 4, step: 0.001 });
  const client = {
    readStatus: async () => ({ keychron: state }), readKeymap: async () => [[4]], readLayerCount: async () => 2,
    remapWarnings: async () => ["Only layer key"], keycodeContext: async () => undefined,
    setKeycode: async () => { writes++; return 5; },
  };
  const args = { layer: 0, row: 0, col: 0, code: 5 };
  assert.deepEqual(await keychronOp(client, "setKey", args, "scope"), { warnings: ["Only layer key"] });
  assert.equal(writes, 0);
  await keychronOp(client, "setKey", { ...args, confirmed: true }, "scope");
  assert.equal(writes, 1);
  await assert.rejects(keychronOp(client, "setActuation", { keys: [[0, 0]], patch: { travel: 1 } }, "scope"), /read-only/);
});

test("SteelSeries writes only the chosen slot by default and checks raw sensitivity", async () => {
  const usage = STEELSERIES_APEX_PRO_2023_SLOTS[0]!;
  let stored = 9;
  const client = {
    readStatus: async () => ({ profileCount: 3 }),
    readAnalogProfile: async () => ({ keys: [{ usage, tenthsMm: 17, rapidTriggerSensitivity: stored, releaseMode: 0 }] }),
    updateProfileSlot: async (slot: number, update: any) => {
      assert.equal(slot, 1);
      assert.deepEqual(update.usages, [usage]);
      stored = update.rapidTriggerSensitivity;
    },
  };
  await writeSteelseriesKeyboard(client, "control:steelseries.kb.slot", 1, "scope");
  const patch = (sensitivity: number) => steelseriesOp(client, "setActuation", { keys: [[0, 0]], patch: { sensitivity } }, "scope");
  await assert.rejects(patch(2.2), /whole number/);
  const changes = await patch(255) as any;
  assert.equal(changes[0].actuation.sensitivity, 255);
  assert.equal(changes[0].actuation.travel, 1.7);
});

test("Wooting removes a per-key override, checks it on a fresh connection and allows optional DKS fields", async () => {
  const status = {
    capabilities: { transport: "arm", perKeyActuation: true, perKeyRapidTrigger: "full" },
    analogProfile: { actuationMm: 1.5 }, perKeyActuation: { overrides: [] as { key: number; actuationMm: number }[] },
  };
  class Device {
    device = { productId: 0x1300 };
    async open() {}
    async close() {}
    async readStatus() { return status; }
    async readRgbCore() { return null; }
    async editPerKeyActuation(key: number, value: number | null, persist: boolean) {
      assert.equal(persist, true);
      assert.equal(value, null);
      status.perKeyActuation.overrides = status.perKeyActuation.overrides.filter(entry => entry.key !== key);
    }
  }
  const client = new Device();
  const board = await wootingOp(client, "keys", {}) as any;
  const key = board.keys.find((key: any) => key.label === "W");
  assert.ok(key);
  status.perKeyActuation.overrides.push({ key: key.code, actuationMm: 0.2 });
  const result = await wootingOp(client, "setActuation", { keys: [[key.row, key.col]], patch: { travelReset: 1 } }) as any;
  assert.equal(result[0].actuation.travel, 1.5);
  await writeWootingKeyboard(client, "control:wooting.kb.akc.kind", "dks", "scope");
  const sections = await wootingSections(client, status, "scope");
  const field = sections.flatMap(s => s.controls).find(c => c.id === "wooting.kb.akc.f.dksKey0");
  assert.equal(field.optional, true);
});
