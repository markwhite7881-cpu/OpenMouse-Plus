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
  version: "1.4.1",
  date: "2026-12-06",
  changes: [
    "New: First Windows release of OpenMouse+, based on OpenMouse Desktop 1.4.0.",
    "New: Russian and English interfaces for the app, installer and device editors.",
    "New: Automatic DPI matching from a reference game and local MADLIONS MAD60 HE configuration.",
    "Improved: Installed game detection, device catalog and USB connection recovery.",
  ],
}];
