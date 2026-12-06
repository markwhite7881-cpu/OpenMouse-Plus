import { readMad60Profile, restoreMad60Profile } from "./keyboard-mad60-profile";

type Client = { madCommand(bytes: number[]): Promise<Uint8Array> };
const extras = new Set(["mad60.resetKeys", "mad60.resetDevice", "mad60.preset.create",
  "mad60.preset.apply", "mad60.preset.update", "mad60.preset.delete"]);
export const isMad60Extra = (id: string) => extras.has(id.replace(/^control:/, ""));

function presetFile(action: string, name = "", content = "") {
  const api = (globalThis as any).__host?.profileFiles;
  if (!api) throw new Error("The local keyboard preset folder is unavailable.");
  const result = JSON.parse(api("mad60." + action, name, content));
  if (result.error) throw new Error(result.error);
  return result.ok;
}

export function mad60ExtraSections() {
  const reset = (id: string, label: string, caption: string) =>
    ({ id, label, kind: "button", current: null, options: [{ label: caption, value: true }] });
  const maintenance = { title: "Factory defaults", controls: [
    reset("mad60.resetKeys", "Key assignments on all four layers", "Restore keys…"),
    reset("mad60.resetDevice", "Entire keyboard configuration", "Factory reset…"),
  ] };
  if (!(globalThis as any).__host?.profileFiles) return [maintenance];
  const names: string[] = presetFile("list");
  const options = [{ value: "", label: "Choose…" }, ...names.map(name => ({ value: name, label: name }))];
  return [
    { title: "Named presets on this computer", controls: [
      { id: "mad60.preset.create", label: "Save current settings as", kind: "text", max: 40, current: "",
        description: "Enter a new preset name and click Save. Includes key assignments, triggers, lighting, advanced keys and macros." },
      ...(names.length ? [
        { id: "mad60.preset.apply", label: "Apply preset to keyboard", kind: "choice", current: "", options },
        { id: "mad60.preset.update", label: "Replace preset with current settings", kind: "choice", current: "", options },
        { id: "mad60.preset.delete", label: "Delete local preset", kind: "choice", current: "", options },
      ] : []),
    ] }, maintenance,
  ];
}

/** Reset actions are confirmed by the native UI. A reset may restart USB, so it is never retried. */
export async function writeMad60Extra(client: Client, action: string, value: unknown): Promise<number | null> {
  const id = action.replace(/^control:/, "");
  if (!isMad60Extra(id)) throw new Error("Unknown MAD60 preset or reset control.");
  if (id === "mad60.resetKeys" || id === "mad60.resetDevice") {
    if (value !== true) throw new Error("Choose a reset action.");
    const request = id === "mad60.resetKeys" ? [6] : [3, 0x96, 0x15];
    const reply = await client.madCommand(request);
    if (reply.length !== 32 || !request.every((b, i) => b === reply[i])) {
      throw new Error("The MAD60 did not acknowledge the reset. Reconnect to read its current settings.");
    }
    return -1;
  }
  if (typeof value !== "string") throw new RangeError("Choose a local preset.");
  const name = value.trim();
  if (!name) return null;
  if (id === "mad60.preset.create") {
    if ([...name].length > 40 || !/^[\p{L}\p{N} _-]+$/u.test(name)) {
      throw new Error("Use up to 40 letters, numbers, spaces, dashes or underscores.");
    }
    const names: string[] = presetFile("list");
    if (names.some(n => n.toLowerCase() === name.toLowerCase())) throw new Error("A preset with that name already exists.");
    presetFile("create", name, JSON.stringify(await readMad60Profile(client)));
    return null;
  }
  if (!(presetFile("list") as string[]).includes(name)) throw new Error("That preset is no longer in the local library.");
  if (id === "mad60.preset.apply") await restoreMad60Profile(client, presetFile("load", name));
  if (id === "mad60.preset.update") presetFile("save", name, JSON.stringify(await readMad60Profile(client)));
  if (id === "mad60.preset.delete") presetFile("delete", name);
  return null;
}
