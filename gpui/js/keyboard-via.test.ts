import assert from "node:assert/strict";
import test from "node:test";

import { placeRotated, viaDefinition, viaOp, viaWantedCode } from "./keyboard-via";

const via = { protocolVersion: 12, layerCount: 4 };

test("loading and removing a local VIA definition invalidates both positive and negative caches", async () => {
  const info = { vendorId: 0x320f, productId: 0x5055 } as any;
  const raw = JSON.stringify({
    name: "Test keyboard", vendorId: "0x320f", productId: "0x5055", matrix: { rows: 1, cols: 2 },
    layouts: { keymap: [[{ r: -90, rx: 0, ry: 0, x: 2 }, "0,0", "0,1"]] },
  });
  let saved: string | null = null;
  let reads = 0;
  const original = (globalThis as any).__host;
  (globalThis as any).__host = {
    invoke: async (command: string, input: string) => {
      const args = JSON.parse(input);
      assert.equal(args.vendorId, info.vendorId);
      assert.equal(args.productId, info.productId);
      if (command === "via_definition_save") {
        saved = args.text;
        return "";
      }
      assert.equal(command, "via_definition");
      reads++;
      return JSON.stringify(saved);
    },
  };
  const client = {
    readStatus: async () => ({ via }), readKeymap: async () => [[4, 5]],
    setKeycode: async () => assert.fail("an invalid key must never be written"),
  };
  try {
    assert.equal(await viaDefinition(info), null);
    assert.equal(await viaDefinition(info), null);
    assert.equal(reads, 1);
    await viaOp(client, info, "useDefinition", { text: raw });
    assert.equal(JSON.parse(saved!).vendorProductId, 0x320f5055);
    const board = await viaOp(client, info, "keys", { layer: 0 }) as any;
    assert.equal(board.compose, true);
    assert.equal(board.keys.length, 2);
    assert.equal(board.width, 1);
    assert.ok(Math.abs(board.keys[0].y - 1) < 1e-9 && Math.abs(board.keys[1].y) < 1e-9);
    await assert.rejects(viaOp(client, info, "useDefinition", { text: "{}" }), /not a VIA/);
    await assert.rejects(viaOp(client, info, "useDefinition", {}), /not a VIA/);
    await assert.rejects(viaOp(client, info, "setKey", { layer: 0, row: -1, col: 0, code: 4 }), /assigned/);
    assert.equal((await viaDefinition(info))?.name, "Test keyboard");
    assert.equal(reads, 2);
    await viaOp(client, info, "useDefinition", { text: null });
    assert.equal(await viaDefinition(info), null);
    assert.equal(reads, 3);
  } finally {
    if (original === undefined) delete (globalThis as any).__host;
    else (globalThis as any).__host = original;
  }
});

test("a key picked with a hold layer or modifier becomes a layer tap or mod tap", () => {
  assert.equal(viaWantedCode({ code: 4 }, via), 0x0004);
  assert.equal(viaWantedCode({ code: 4, hold: { layer: 1 } }, via), 0x4104);
  assert.equal(viaWantedCode({ code: 4, hold: { mods: 0x01 } }, via), 0x2104);
  assert.equal(viaWantedCode({ code: 4, hold: { mods: 0x12 } }, via), 0x3204);
  assert.equal(viaWantedCode({ code: 4, hold: { mods: 0x01 } }, { ...via, protocolVersion: 9 }), 0x6104);
});

test("a typed keycode is read the way VIA writes it", () => {
  assert.equal(viaWantedCode({ text: "LT(1,KC_A)" }, via), 0x4104);
  assert.equal(viaWantedCode({ text: "MT(MOD_LCTL,KC_A)" }, via), 0x2104);
  assert.equal(viaWantedCode({ text: "LCTL(KC_A)" }, via), 0x0104);
  assert.equal(viaWantedCode({ text: "0x4104" }, via), 0x4104);
});

test("keycodes the keyboard cannot use are refused", () => {
  assert.throws(() => viaWantedCode({ text: "LT(banana)" }, via), /not a keycode/);
  assert.throws(() => viaWantedCode({ text: "LT(7,KC_A)" }, via), /doesn't have that layer/);
  for (const name of ["TO", "MO", "DF", "TG", "OSL", "TT"]) {
    for (const protocolVersion of [9, 12]) {
      assert.throws(() => viaWantedCode({ text: `${name}(7)` }, { ...via, protocolVersion }), /doesn't have that layer/, `${name} ${protocolVersion}`);
      assert.ok(viaWantedCode({ text: `${name}(3)` }, { ...via, protocolVersion }) > 0xff, `${name} ${protocolVersion}`);
    }
  }
  assert.throws(() => viaWantedCode({ text: "0x5227" }, via), /doesn't have that layer/);
  for (const text of ["MT(MOD_LCTL | MOD_RSFT,KC_A)", "LCTL(RSFT(KC_A))", "C(RSFT(KC_A))"]) assert.throws(() => viaWantedCode({ text }, via), /not a keycode/, text);
  assert.equal(viaWantedCode({ text: "MT(MOD_RCTL | MOD_RSFT,KC_A)" }, via), 0x3304);
  assert.equal(viaWantedCode({ text: "LCTL(KC_RSFT)" }, via), 0x01e5);
  assert.throws(() => viaWantedCode({ code: 4, hold: { layer: 4 } }, via), /doesn't have that layer/);
  assert.throws(() => viaWantedCode({ code: 0x5101, hold: { layer: 1 } }, via), /Only ordinary keys/);
  assert.throws(() => viaWantedCode({ code: 1, hold: { layer: 1 } }, via), /Only ordinary keys/);
});

test("a rotated key is placed where its rotated centre lands", () => {
  const near = (key: Parameters<typeof placeRotated>[0], x: number, y: number) => {
    const placed = placeRotated(key);
    assert.ok(Math.abs(placed.x - x) < 1e-9 && Math.abs(placed.y - y) < 1e-9, `${placed.x},${placed.y}`);
  };
  near({ x: 3, y: 2, w: 1.5, h: 1, r: 0, rx: 9, ry: 9 }, 3, 2);
  near({ x: 2, y: 0, w: 1, h: 1, r: 90, rx: 0, ry: 0 }, -1, 2);
  near({ x: 2, y: 0, w: 1, h: 1, r: -90, rx: 0, ry: 0 }, 0, -3);
  near({ x: 1, y: 1, w: 2, h: 1, r: 10, rx: 2, ry: 1.5 }, 1, 1);
});
