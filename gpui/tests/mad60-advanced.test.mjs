import assert from "node:assert/strict";
import test from "node:test";
import { mad60AdvancedSections, readMad60AdvancedSlot, saveMad60AdvancedSlot, writeMad60Advanced } from "../js/keyboard-mad60-advanced.ts";

const set = (board, field, value) => writeMad60Advanced(board, "control:mad60.advanced." + field, value);
const control = async (board, field) => (await mad60AdvancedSections(board))[0].controls.find(c => c.id === "mad60.advanced." + field);

class Board {
  constructor(id) {
    this.device = { productId: id };
    this.records = new Map();
    this.writes = [];
    this.reads = [];
    // Bytes 7..17 of the two real SOCD replies from the 105D on firmware 1.06.
    this.records.set("32/0", [2, 0, 0, 40, 0, 1, 2, 1, 2, 3, 0]);
    this.records.set("32/1", [2, 1, 0, 40, 0, 1, 1, 2, 2, 2, 0]);
  }
  async madCommand(request) {
    const r = Array.from(request);
    const tapDance = r[0] === 0xfe;
    assert.ok(tapDance ? r[1] === 0x0d : r[1] === 0x96 && [0x20, 0x0f].includes(r[2]));
    const get = tapDance ? r[2] === 1 : r[0] === 2 && r[5] === 1;
    const at = tapDance ? 4 : 7;
    const index = r[at - 1];
    const key = (tapDance ? "entry" : r[2]) + "/" + index;
    if (get) this.reads.push(r);
    else {
      assert.ok(tapDance ? r[2] === 2 : r[0] === 3 && r[5] === 3);
      this.writes.push(r);
      if (!this.ignoreWrite) this.records.set(key, r.slice(at));
    }
    const bytes = new Uint8Array(32);
    bytes.set(r.slice(0, at));
    if (get) bytes.set(this.records.get(key) ?? (tapDance ? [0, 0, 0, 0, 0, 200] : []), at);
    if (this.wrongSlot) bytes[at - 1]++;
    return bytes;
  }
}

test("opposing pairs show the board's physical keys and hundredth-mm point; only Save writes", async () => {
  const board = new Board(1);
  assert.equal((await control(board, "pair.0.first")).current, 29);
  assert.equal((await control(board, "pair.0.second")).current, 31);
  assert.equal((await control(board, "pair.0.point")).current, 0.4);
  await set(board, "pair.0.mode", 5);
  assert.equal((await control(board, "pair.0.mode")).current, 5);
  assert.equal(board.writes.length, 0);
  await set(board, "pair.0.apply", true);
  assert.deepEqual(board.writes, [[3, 0x96, 0x20, 0, 0, 3, 0, 5, 0, 0, 40, 0, 1, 2, 1, 2, 3, 0]]);
  assert.deepEqual(board.records.get("32/1"), [2, 1, 0, 40, 0, 1, 1, 2, 2, 2, 0]);
});

test("empty slot can be built in any field order; changed or overlapping pairs are rejected", async () => {
  const board = new Board(2);
  await set(board, "slot", 5);
  await set(board, "pair.5.first", 29);
  await set(board, "pair.5.second", 30);
  await set(board, "pair.5.mode", 1);
  await assert.rejects(set(board, "pair.5.apply", true), /belongs to pair/);
  assert.equal(board.writes.length, 0);
  await set(board, "pair.5.first", 35);
  await set(board, "pair.5.second", 36);
  await set(board, "pair.5.point", 1.23);
  await set(board, "pair.5.apply", true);
  assert.deepEqual(board.records.get("32/5"), [1, 5, 0, 123, 0, 0, 2, 7, 2, 8, 0]);
  await set(board, "pair.5.mode", 2);
  board.records.get("32/5")[5] = 1;
  await assert.rejects(set(board, "pair.5.apply", true), /changed on the keyboard/);
  await set(board, "pair.5.discard", true);
  assert.equal((await control(board, "pair.5.rt")).current, true);
  await set(board, "pair.5.mode", 0);
  await set(board, "pair.5.apply", true);
  assert.equal(board.records.get("32/5")[0], 0);
});

test("MT and TGL use separate banks, keep untouched fields and confirm the result", async () => {
  const board = new Board(3);
  await set(board, "bank", "mt");
  await set(board, "mt.0.tap", 4);
  await set(board, "mt.0.hold", 0xe0);
  await set(board, "mt.0.delay", 220);
  await set(board, "mt.0.apply", true);
  assert.deepEqual(board.writes[0], [0xfe, 0x0d, 2, 0, 0, 4, 0, 0xe0, 0, 220]);
  await set(board, "bank", "tgl");
  await set(board, "tgl.0.tap", 0x2c);
  await set(board, "tgl.0.apply", true);
  assert.deepEqual(board.writes[1], [0xfe, 0x0d, 2, 20, 0, 0x2c, 0, 0, 0, 200]);
  board.ignoreWrite = true;
  await set(board, "tgl.0.tap", 0xe1);
  await assert.rejects(set(board, "tgl.0.apply", true), /different advanced settings/);
});

test("DKS saves four independent big-endian masks and keycodes without replacing other outputs", async () => {
  const board = new Board(4);
  await set(board, "bank", "dks");
  const bytes = [0x02, 0x09, 0, 4, 0, 8, 0, 5, 0, 0, 0, 0, 0, 0, 0, 0];
  board.records.set("15/0", bytes);
  await set(board, "dks.0.action", 3);
  await set(board, "dks.0.key3", 0xe2);
  await set(board, "dks.0.mask3", "1000000001");
  await set(board, "dks.0.apply", true);
  assert.deepEqual(board.writes[0], [3, 0x96, 15, 0, 0, 3, 0, ...bytes.slice(0, 12), 2, 1, 0, 0xe2]);
  assert.equal((await control(board, "dks.0.pattern3")).current, 513);
  await assert.rejects(set(board, "dks.0.mask3", "101"), /ten binary digits/);
});

test("rejects invalid indices, bad record lengths and replies from another slot", async () => {
  const board = new Board(5);
  await assert.rejects(readMad60AdvancedSlot(board, "dks", 20), /from 0 to 19/);
  await assert.rejects(saveMad60AdvancedSlot(board, "mt", 0, [3]), /invalid record/);
  assert.equal(board.writes.length, 0);
  board.wrongSlot = true;
  await assert.rejects(readMad60AdvancedSlot(board, "tgl", 19), /different advanced slot/);
});
