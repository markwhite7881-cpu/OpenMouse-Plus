// Optional per-version overrides for the auto-generated changelog.
//
// By default, gpui/js/build.mjs generates release notes automatically from git
// tags and Conventional Commits (`feat:` -> New, `perf:` -> Improved,
// `fix:` -> Fixed). Add an entry here only if you want custom wording for a
// specific release version.

export type ChangelogPlatform = "windows" | "macos" | "linux";

export type ChangelogItem =
  | string
  | {
      text: string;
      platforms?: ChangelogPlatform[];
    };

export interface ChangelogEntry {
  version: string;
  /** ISO date (YYYY-MM-DD), not a Date - this is display-only, never compared. */
  date: string;
  changes: ChangelogItem[];
}

export const CHANGELOG: ChangelogEntry[] = [{
  version: "1.5.0",
  date: "2026-12-26",
  changes: [
    "New: OpenMouse+ checks the result of a sensitivity transfer using fresh in-game turns. You can undo the transfer.",
    "New: Game profiles can follow window focus and set Windows pointer speed.",
    "New: Battery history, remaining time, full-charge alerts and automatic polling rate control.",
    "New: Interactive button maps, G-Shift and a macro library for compatible mice.",
    "Improved: More mouse and keyboard drivers, local VIA imports, settings search and USB hub detection.",
    "Fixed: DPI follows the supported steps. Logitech Host settings recover after sleep.",
  ],
}, {
  version: "1.4.1",
  date: "2026-12-06",
  changes: [
    "New: First Windows release of OpenMouse+, based on OpenMouse Desktop 1.4.0.",
    "New: Russian and English interfaces for the app, installer and device editors.",
    "New: Automatic DPI matching from a reference game and local MADLIONS MAD60 HE configuration.",
    "Improved: Installed game detection, device catalog and USB connection recovery.",
  ],
}];
