# OpenMouse+

**Keep your mouse travel consistent across games.** Pick a game where your aim feels right. OpenMouse+ then adjusts mouse DPI for other games to match the physical distance you move for a full turn. This also helps if you prefer high desktop DPI and a game's lowest sensitivity still feels too fast.

**[Download for Windows x64](https://github.com/markwhite7881-cpu/OpenMouse-Plus/releases/latest/download/OpenMouseStudioSetup.exe)** · [Release notes](https://github.com/markwhite7881-cpu/OpenMouse-Plus/releases/latest) · [Русский](../README.md)

## From Deadlock to Counter-Strike 2

1. Open **Games → Deadlock**, choose your mouse, and click **Use this game as reference** under **Match sensitivity**. For Deadlock and CS2, OpenMouse+ can read the game's saved Steam settings locally.
2. Leave the app running and launch another game. When a visual measurement is needed, play at hip fire and make a few natural turns to the left and right. Background matching also works with recognized games outside Steam or the catalog.
3. Once the measurements agree, OpenMouse+ applies the nearest supported DPI immediately and saves a profile for the next launch. When the game closes, your desktop settings return.

![Deadlock reference profile showing 38.10 cm per turn at 1600 DPI](showcase/deadlock-reference.png)

In the example below, **1100 DPI** in Counter-Strike 2 gives **37.79 cm per turn**, within about three millimeters of the Deadlock reference of **38.10 cm**. These are native Windows screenshots with example profiles. Your result depends on the games' settings and your mouse's supported DPI steps.

![Counter-Strike 2 match at 1100 DPI and 37.79 cm per turn](showcase/cs2-match.png)

## Compatibility

Automatic matching requires a supported mouse with readable and writable DPI. Open **Supported devices** to check your model. The reference describes horizontal hip-fire turns. Camera acceleration, zoom and scenes without visible landmarks can prevent a reliable measurement. In that case your existing DPI stays in place.

You can also add a game's executable manually, configure supported devices and explore your USB topology. The [MAD60 HE guide](mad60-he.md) covers the local keyboard editor.

![OpenMouse+ game library on Windows](showcase/games.png)

## Project

This independent fork is based on OpenMouse Desktop 1.4.0. Windows updates come from this repository and downloads are verified with SHA-256. [Build instructions](../README.md#сборка-из-исходников) · [Upstream project](https://github.com/OpenMouse-Project/Desktop) · [GNU AGPL-3.0-or-later](../LICENSE)
