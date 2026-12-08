import assert from "node:assert/strict";
import test from "node:test";
import {
  MAD60_LAYOUT, mad60KeysOp, readMad60PerformanceProfile, restoreMad60PerformanceProfile, validateMad60PerformanceProfile,
} from "../js/keyboard-mad60-keys.ts";

// In-memory 105d with separate working and persistent tables. Commands must
// fit its actual 32-byte report. Flash is committed only at the final packet.
class Board {
  matrix = new Uint8Array(560);
  travel = new Uint8Array(140);
  rapid = new Uint8Array(350);
  commands = [];
  staging = null;
  drop = false;

  constructor() {
    for (const { row, col, standard } of MAD60_LAYOUT) {
      const i = row * 14 + col;
      this.matrix.set([standard >> 8, standard & 255], i * 2);
      this.travel.set([0, 100], i * 2);
      this.rapid.set([0, 0, 20, 0, 20], i * 5);
    }
    // One Q sample taken from the real board. 0x0028 corresponds to 0.40 mm.
    this.travel.set([0, 40], 15 * 2);
    this.rapid.set([1, 0, 20, 0, 20], 15 * 5);
    this.matrix.set([0, 0x35, 0, 0x3a], 140);
  }

  async madCommand(bytes) {
    const reply = new Uint8Array(32);
    reply.set(bytes);
    this.commands.push([...bytes]);
    const [op, a, b, c, d, e, first, count, flash] = bytes;
    if (op === 0x12) {
      const offset = (a << 8) + b;
      reply.set(this.matrix.slice(offset, offset + c), 4);
    } else if (op === 4 || op === 5) {
      const offset = ((5 * a + b) * 14 + c) * 2;
      if (op === 5 && !this.drop) this.matrix.set([d, e], offset);
      if (op === 4) reply.set(this.matrix.slice(offset, offset + 2), 4);
    } else {
      assert.equal(a, 0x96);
      assert.equal(c + d + e, 0);
      assert.ok(b === 13 || b === 14);
      const table = b === 13 ? this.travel : this.rapid;
      const width = b === 13 ? 2 : 5;
      assert.ok(first + count <= 70 && count > 0);
      if (op === 2) reply.set(table.slice(first * width, (first + count) * width), 8);
      else {
        assert.equal(op, 3);
        assert.equal(bytes.length, 9 + count * width);
        if (first === 0) {
          assert.equal(flash, 1);
          this.staging = { bytes: new Uint8Array(table.length), next: 0 };
        }
        assert.equal(this.staging.next, first);
        this.staging.bytes.set(bytes.slice(9), first * width);
        this.staging.next += count;
        if (this.staging.next === 70) {
          assert.equal(flash, 2);
          if (!this.drop) table.set(this.staging.bytes);
          this.staging = null;
        }
      }
    }
    return reply;
  }
}

test("all 61 switches, four layers and firmware-specific assignments reach the GPUI panel", async () => {
  const client = new Board();
  const base = await mad60KeysOp(client, "keys", { layer: 0 });
  assert.equal(base.keys.length, 61);
  assert.equal(base.layers, 4);
  assert.equal(base.keys.filter(k => k.x + k.w === 15).length, 5);
  const q = base.keys.find(k => k.row === 1 && k.col === 1);
  assert.deepEqual(q.actuation, { mode: 1, travel: 0.4, rtRelease: 0.2, rtPress: 0.2 });
  assert.equal(q.standardLabel, "Q");
  assert.ok(base.categories.flatMap(group => group.keys).some(key => key.code === 0x7820));
  const fn = await mad60KeysOp(client, "keys", { layer: 1 });
  assert.equal(fn.keys[0].code, 0x35);
  assert.equal(fn.keys[1].code, 0x3a);
  assert.ok(client.commands.every(cmd => [2, 0x12].includes(cmd[0])));
});

test("live travel reads the selected physical switch in hundredths of a millimetre", async () => {
  const seen = [];
  const client = { async madCommand(header) {
    seen.push(header);
    const value = header[2] === 0x0a ? [1, 94] : [9, 0x32];
    return Uint8Array.from([...header, ...value, ...new Uint8Array(25)]);
  } };
  assert.deepEqual(await mad60KeysOp(client, "travel", { row: 1, col: 1 }), { row: 1, col: 1, mm: 3.5, adc: 2354 });
  assert.deepEqual(seen, [[2, 0x96, 0x0a, 1, 1], [2, 0x96, 0x09, 1, 1]]);
  await assert.rejects(mad60KeysOp(client, "travel", { row: 2, col: 12 }), RangeError);
  assert.equal(seen.length, 2);
});

test("remap changes one key on one layer, confirms through a separate read, and skips repeated edits", async () => {
  const client = new Board();
  const args = { layer: 3, row: 4, col: 13, code: 0x770f };
  await mad60KeysOp(client, "setKey", args);
  assert.deepEqual(client.commands, [[4, 3, 4, 13], [5, 3, 4, 13, 0x77, 15], [4, 3, 4, 13]]);
  assert.equal(client.matrix.at(-1), 15);
  await mad60KeysOp(client, "setKey", args);
  assert.equal(client.commands.length, 4);
  client.drop = true;
  await assert.rejects(mad60KeysOp(client, "setKey", { ...args, code: 4 }), /different key/);
  for (const bad of [{ ...args, layer: -1 }, { ...args, row: 3, col: 12 }, { ...args, code: 0xffff }]) {
    await assert.rejects(mad60KeysOp(client, "setKey", bad), RangeError);
  }
});

test("selected changes persist via complete table and leave every unrelated byte intact", async () => {
  const client = new Board();
  client.travel.set([0xac, 0xdc], 40 * 2); // An unpopulated matrix cell
  const before = client.travel.slice(), rtBefore = client.rapid.slice();
  const args = { keys: [[1,1], [1,1], [4,13]], patch: { travel: 3.49, rtPress: 0.17 } };
  const result = await mad60KeysOp(client, "setActuation", args);
  assert.equal(result.length, 2);
  for (const i of [15, 69]) { before.set([1, 93], i * 2); rtBefore[i * 5 + 4] = 17; }
  assert.deepEqual(client.travel, before);
  assert.deepEqual(client.rapid, rtBefore);
  assert.deepEqual(result[0].actuation, { mode: 1, travel: 3.49, rtRelease: 0.2, rtPress: 0.17 });
  client.commands = [];
  await mad60KeysOp(client, "setActuation", args);
  assert.ok(client.commands.every(cmd => cmd[0] === 2));
});

test("bad selections, values, incomplete blocks and flash readback mismatches are rejected", async () => {
  const client = new Board();
  for (const args of [
    { keys: [[0,0],[4,5]], patch: { travel: 1 } }, { keys: [[0,0]], patch: { mode: 2 } },
    { keys: [], patch: { rtRelease: 1 } }, { keys: [[0,0]], patch: { travel: 0.09 } },
    { keys: [[0,0]], patch: { rtPress: 0.001 } }, { keys: [[0,0]], patch: { rtPress: 3.51 } },
  ]) await assert.rejects(mad60KeysOp(client, "setActuation", args), RangeError);
  assert.equal(client.commands.length, 0);
  await assert.rejects(mad60KeysOp({ madCommand: async () => new Uint8Array(4) }, "keys", {}), /mismatched/);
  client.drop = true;
  await assert.rejects(mad60KeysOp(client, "setActuation", { keys: [[0,0]], patch: { travel: 1.15 } }), /different trigger/);
});

test("an interrupted Rapid Trigger update restores the already committed travel table", async () => {
  const board = new Board();
  const originalTravel = board.travel.slice();
  const originalRapid = board.rapid.slice();
  const send = board.madCommand.bind(board);
  let interrupted = false;
  board.madCommand = async bytes => {
    if (!interrupted && bytes[0] === 3 && bytes[2] === 14 && bytes[6] > 0) {
      interrupted = true;
      throw new Error("Simulated interruption during Rapid Trigger transfer");
    }
    return send(bytes);
  };
  await assert.rejects(mad60KeysOp(board, "setActuation", {
    keys: [[1, 1]], patch: { travel: 0.75, rtPress: 0.33 },
  }));
  assert.ok(interrupted);
  assert.deepEqual(board.travel, originalTravel);
  assert.deepEqual(board.rapid, originalRapid);
});

test("profile validation precedes I/O and full restore preserves unused slots", async () => {
  const client = new Board();
  const profile = await readMad60PerformanceProfile(client);
  assert.equal(profile.keys.length, 61);
  assert.deepEqual(validateMad60PerformanceProfile(profile), profile);
  client.commands = [];
  await assert.rejects(restoreMad60PerformanceProfile(client, {keys: profile.keys.slice(1)}), /61/);
  await assert.rejects(restoreMad60PerformanceProfile(client, {keys: profile.keys.map(() => profile.keys[0])}), /Duplicate/);
  assert.equal(client.commands.length, 0);
  profile.keys[0].travel = 0.99;
  client.rapid[40 * 5] = 0xa8;
  await restoreMad60PerformanceProfile(client, profile);
  assert.equal(client.travel[1], 99);
  assert.equal(client.rapid[40 * 5], 0xa8);
});

test("live matrix reads simultaneous physical switches with big-endian rows", async () => {
  const client = { async madCommand(header) {
    assert.deepEqual(header, [2, 3]);
    return Uint8Array.of(2, 3, 0, 0, 0, 4, 0, 2, 0x20, 0, 0x20, 0x40);
  }};
  assert.deepEqual(await mad60KeysOp(client, "switchMatrix", {}), [0, 4, 2, 8192, 8256]);
  await assert.rejects(mad60KeysOp({ madCommand: async () => Uint8Array.of(2, 3) }, "switchMatrix", {}));
});
