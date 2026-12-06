import assert from "node:assert/strict";
import { test } from "node:test";
import { fileURLToPath } from "node:url";
import { build } from "esbuild";

const bundle = await build({
  entryPoints: [fileURLToPath(new URL("../js/keyboard-mad60-settings.ts", import.meta.url))],
  bundle: true, write: false, format: "esm", platform: "node",
});
const { mad60LightingOp: lighting, mad60Write, mad60Sections, readMad60SettingsProfile,
  restoreMad60SettingsProfile, validateMad60SettingsProfile } =
  await import("data:text/javascript;base64," + Buffer.from(bundle.outputFiles[0].contents).toString("base64"));

class Board {
  light = [2, 0, 75, 10, 20, 30, 137];
  feature = [0, 0, 1, 0, 1];
  zones = [0, 16, 0, 28];
  falseTouch = [1];
  gameMode = [0];
  colours = Array.from({ length: 70 }, (_, i) => [i, 2, 3]);
  writes = [];
  saves = 0;
  rejectColourAt = -1;
  ignoreFeature = false;

  async madCommand(bytes) {
    const [command, channel, sub, col, count] = bytes;
    const reply = new Uint8Array(32);
    reply.set(bytes);
    if ([3, 7].includes(command)) this.writes.push([...bytes]);
    if (channel === 0x96) {
      if (sub === 0x12 && command === 3) { this.saves++; return reply; }
      const field = { 0x11: "feature", 0x0b: "zones", 0x1d: "falseTouch", 0x1e: "gameMode" }[sub];
      assert.ok(field);
      if (command === 2) reply.set(this[field], 3);
      else if (command === 3 && !(this.ignoreFeature && field === "feature")) this[field] = bytes.slice(3);
    } else if (channel === 0x41) {
      if (command === 7) this.light = bytes.slice(2);
      else reply.set(this.light, 2);
    } else {
      const first = sub * 14 + col;
      assert.ok(count > 0 && count <= 8 && col + count <= 14);
      if (command === 7 && channel === 0x42) {
        if (first === this.rejectColourAt) this.rejectColourAt = -1;
        else for (let i = 0; i < count; i++) this.colours[first + i] = bytes.slice(5 + 3 * i, 8 + 3 * i);
      } else {
        assert.equal(command, 8); assert.equal(channel, 0x45);
        reply.set(this.colours.slice(first, first + count).flat(), 5);
      }
    }
    return reply;
  }
}

test("effect and brightness changes use FGG values and preserve the exact previous brightness", async () => {
  const b = new Board();
  const l = await lighting(b, "lighting");
  assert.equal(l.effects.length, 20);
  assert.equal(l.brightness, 137);
  assert.equal(l.brightnessMax, 210);
  assert.equal(l.speed, 75);
  assert.equal(l.multiColour, false);
  assert.equal(l.saveColours, true);
  const changed = await lighting(b, "setLighting", { ...l, effect: 6, rgb: [31, 49, 89] });
  assert.deepEqual(b.light, [6, 0, 75, 31, 49, 89, 137]);
  const off = await lighting(b, "setLighting", { ...changed, on: false, brightness: 210 });
  assert.equal(b.light[0], 0);
  assert.equal(b.light[6], 210);
  assert.equal(off.effect, 6);
  await assert.rejects(lighting(b, "setLighting", { ...off, effect: 200 }), /effect/);
  b.feature[0] = 1;
  const writes = b.writes.length;
  await assert.rejects(lighting(b, "setLighting", { ...off, on: true }), /locked/);
  assert.equal(b.writes.length, writes);
});

test("paint addresses physical keys, reads settings back and commits colours only on explicit save", async () => {
  const b = new Board();
  const board = await lighting(b, "keyColours");
  assert.equal(board.keys.length, 61);
  assert.equal(new Set(board.keys.map(k => k.col)).size, 61);
  assert.equal(board.keys.find(k => k.col === 14).row, 1);
  assert.deepEqual(board.keys.find(k => k.col === 14).colour, [14, 2, 3]);
  await assert.rejects(lighting(b, "setKeyColours", { keys: [40], rgb: [1, 2, 3] }), /physical/);
  const original = structuredClone(b.colours);
  const result = await lighting(b, "setKeyColours", { keys: [14, 13, 14, 15], rgb: [7, 8, 9] });
  assert.equal(b.light[0], 1);
  assert.deepEqual(result.keys.map(k => k.col), [13, 14, 15]);
  assert.deepEqual(b.colours, original.map((rgb, i) => [13, 14, 15].includes(i) ? [7, 8, 9] : rgb));
  assert.equal(b.saves, 0);
  await lighting(b, "saveColours");
  assert.equal(b.saves, 1);
});

test("a rejected later colour write rolls back earlier confirmed keys and preserves the effect", async () => {
  const b = new Board(), original = structuredClone(b.colours);
  b.rejectColourAt = 14;
  await assert.rejects(lighting(b, "setKeyColours", { keys: [13, 14], rgb: [1, 1, 1] }), /did not confirm/);
  assert.deepEqual(b.colours, original);
  assert.equal(b.light[0], 2);
  assert.equal(b.saves, 0);
});

test("general settings preserve sibling fields, use inverted six-key rollover, and read back hundredths", async () => {
  const b = new Board();
  const sections = await mad60Sections(b, { atk: {
    feature: { exchangeWasd: 0, macMode: 1, winLock: 0, nkro: 1 }, deadZone: {}, bottomOptimize: true,
  } });
  const controls = new Map(sections.flatMap(s => s.controls).map(c => [c.id, c]));
  assert.equal(controls.get("mad60.deadTop").current, 0.16);
  assert.equal(controls.get("mad60.deadTop").step, 0.02);
  assert.equal(controls.get("mad60.sixKey").current, false);
  assert.deepEqual(await mad60Sections(b, { atk: {} }), []);
  await mad60Write(b, "control:mad60.sixKey", true);
  assert.deepEqual(b.feature, [0, 0, 1, 0, 0]);
  await mad60Write(b, "mad60.deadBottom", 0.96);
  assert.deepEqual(b.zones, [0, 16, 0, 96]);
  await assert.rejects(mad60Write(b, "mad60.deadTop", 0.999), /steps/);
  await assert.rejects(mad60Write(b, "mad60.deadTop", 0.99), /steps/);
  b.ignoreFeature = true;
  await assert.rejects(mad60Write(b, "mad60.winLock", true), /did not confirm/);
});

test("settings profiles round-trip all physical colours and settings, and reject invalid imports before writing", async () => {
  const source = new Board(), before = await readMad60SettingsProfile(source);
  const changed = structuredClone(before);
  changed.input.mac = false;
  changed.input.falseTouch = false;
  changed.deadZone.top = 40;
  changed.light.effect = 31;
  changed.colours[13] = [1, 21, 5];
  changed.colours[14] = [1, 22, 5];
  await restoreMad60SettingsProfile(source, changed);
  assert.deepEqual(await readMad60SettingsProfile(source), changed);
  assert.equal(source.saves, 0);
  const writes = source.writes.length;
  await restoreMad60SettingsProfile(source, changed);
  assert.equal(source.writes.length, writes);
  await assert.rejects(restoreMad60SettingsProfile(source, { ...changed, vendorFlags: { rgbArea: 0, gameMode: 1 } }), /different/);
  assert.equal(source.writes.length, writes);
  for (const bad of [{ ...changed, colours: [] }, { ...changed, input: {} },
    { ...changed, light: { ...changed.light, brightness: 211 } }]) {
    assert.throws(() => validateMad60SettingsProfile(bad));
    await assert.rejects(restoreMad60SettingsProfile(source, bad));
  }
  assert.equal(source.writes.length, writes);
});
