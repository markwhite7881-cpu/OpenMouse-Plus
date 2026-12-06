import assert from "node:assert/strict";
import { test } from "node:test";
import { fileURLToPath } from "node:url";
import { build } from "esbuild";

const bundled = await build({
  entryPoints: [fileURLToPath(new URL("../js/keyboard-mad60-extras.ts", import.meta.url))],
  bundle: true, format: "esm", platform: "node", write: false,
  plugins: [{ name: "simulated-profile", setup(builder) {
    builder.onResolve({ filter: /\.\/keyboard-mad60-profile$/ }, () => ({ path: "profile", namespace: "test" }));
    builder.onLoad({ filter: /.*/, namespace: "test" }, () => ({
      contents: "export async function readMad60Profile(c){return c.snapshot} export async function restoreMad60Profile(c,v){c.snapshot=JSON.parse(v)}",
    }));
  } }],
});
const { mad60ExtraSections, isMad60Extra, writeMad60Extra } =
  await import("data:text/javascript;base64," + Buffer.from(bundled.outputFiles[0].contents).toString("base64"));

test("the two reset scopes use distinct commands and require explicit button input", async () => {
  const requests = [];
  const client = { async madCommand(command) { requests.push(command); const reply = new Uint8Array(32); reply.set(command); return reply; } };
  assert.ok(isMad60Extra("control:mad60.resetKeys"));
  await assert.rejects(writeMad60Extra(client, "mad60.resetKeys", 1));
  assert.equal(requests.length, 0);
  assert.equal(await writeMad60Extra(client, "control:mad60.resetKeys", true), -1);
  assert.equal(await writeMad60Extra(client, "mad60.resetDevice", true), -1);
  assert.deepEqual(requests, [[6], [3, 0x96, 0x15]]);
  await assert.rejects(writeMad60Extra({ madCommand: () => new Uint8Array(32) }, "mad60.resetDevice", true), /acknowledge/);
});

test("local presets use a separate folder and survive creating, updating, applying and deleting", async () => {
  const files = new Map();
  globalThis.__host = { profileFiles(action, name, text) {
    assert.ok(action.startsWith("mad60."));
    switch (action.slice(6)) {
      case "list": return JSON.stringify({ ok: [...files.keys()] });
      case "create": assert.ok(!files.has(name)); files.set(name, text); break;
      case "save": files.set(name, text); break;
      case "load": return JSON.stringify({ ok: files.get(name) });
      case "delete": files.delete(name); break;
      default: throw new Error("Unexpected operation");
    }
    return '{"ok":true}';
  } };
  try {
    const client = { snapshot: { keyboard: 105, volume: 6 } };
    assert.equal(mad60ExtraSections()[0].controls.length, 1);
    await writeMad60Extra(client, "mad60.preset.create", "Arena");
    assert.equal(mad60ExtraSections()[0].controls.length, 4);
    await assert.rejects(writeMad60Extra(client, "mad60.preset.create", "arena"));
    await assert.rejects(writeMad60Extra(client, "mad60.preset.create", "../Escaped"));
    client.snapshot.volume = 12;
    await writeMad60Extra(client, "mad60.preset.apply", "Arena");
    assert.equal(client.snapshot.volume, 6);
    client.snapshot.volume = 3;
    await writeMad60Extra(client, "mad60.preset.update", "Arena");
    assert.equal(JSON.parse(files.get("Arena")).volume, 3);
    await writeMad60Extra(client, "mad60.preset.delete", "");
    assert.equal(files.size, 1);
    await writeMad60Extra(client, "mad60.preset.delete", "Arena");
    assert.equal(files.size, 0);
    await assert.rejects(writeMad60Extra(client, "mad60.preset.apply", "Arena"));
  } finally { delete globalThis.__host; }
});
