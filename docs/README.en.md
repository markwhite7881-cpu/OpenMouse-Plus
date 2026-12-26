# OpenMouse+

**Configure gaming mice and keyboards on Windows.** Remap buttons, adjust lighting and save settings for each game. Choose one game where aiming feels right. OpenMouse+ can then match DPI in a new game and check the result against fresh camera turns.

**[Download for Windows x64](https://github.com/markwhite7881-cpu/OpenMouse-Plus/releases/latest/download/OpenMouseStudioSetup.exe)** · [What’s new in 1.5.0](https://github.com/markwhite7881-cpu/OpenMouse-Plus/releases/tag/v1.5.0) · [Match sensitivity](#match-mouse-sensitivity-across-games) · [Русский](../README.md)

![OpenMouse+ device overview on Windows](showcase/overview.png)

**Already on 1.4.1?** Open **Updates → Check for updates → Download & install**. With automatic checks enabled, the app also notifies you at startup or while it’s running.

## What you can configure

| Area | What you can do |
| --- | --- |
| Mouse | Choose DPI steps supported by the sensor, set polling rate and lift-off distance. On compatible models, select a button on the diagram to assign a command, keyboard shortcut or G-Shift action. |
| Keyboard | Remap keys, switch layers, record macros and adjust lighting. Compatible magnetic boards offer actuation and Rapid Trigger settings. Import a local JSON layout definition for VIA keyboards. |
| Game profiles | Save mouse settings and Windows pointer speed per game. With focus switching enabled, Alt+Tab restores your usual settings and returning to the game reapplies its profile. |
| Sensitivity matching | Pick a reference once. OpenMouse+ matches DPI in newly recognized games, measures the difference and lets you undo a transfer. |
| Battery | Review the last 24 hours, 7 days or 30 days, see estimated runtime and compare drain at different polling rates. Enable charge notifications or let the app temporarily lower polling when the battery runs low. |
| USB map | Trace a device to its controller, identify external and onboard motherboard hubs, compare ports and copy a connection report. |
| Plugins | Display DPI, polling rate and battery level in an OBS overlay. Discord Rich Presence can show your mouse and current game. |

Available controls depend on your model and firmware. Look up your device under **Supported devices**, then select it in **Overview**. The app is available in English and Russian. [MAD60 HE editor guide](mad60-he.md)

## Interface

Click a screenshot for the full-size view. These examples show the Russian interface with sample data.

| Button assignments | Battery history and runtime |
| --- | --- |
| [![Mouse button diagram and assignments](showcase/buttons.png)](showcase/buttons.png) | [![Battery history, runtime and drain by polling rate](showcase/battery.png)](showcase/battery.png) |

| Mouse settings | Keyboard editor |
| --- | --- |
| [![DPI and mouse details](showcase/mouse.png)](showcase/mouse.png) | [![Key layout and assignments](showcase/keyboard.png)](showcase/keyboard.png) |

| Games | USB map |
| --- | --- |
| [![Game library and profiles](showcase/games.png)](showcase/games.png) | [![Devices, hubs and controllers](showcase/usb.png)](showcase/usb.png) |

| Plugins | Settings |
| --- | --- |
| [![OBS overlay and Discord status](showcase/plugins.png)](showcase/plugins.png) | [![Settings search and appearance](showcase/settings.png)](showcase/settings.png) |

## Match mouse sensitivity across games

Pick a game where aiming feels comfortable. OpenMouse+ saves how far you move your mouse for a full horizontal turn, then finds a DPI setting that gives you close to the same travel in other games. Your reference can be a game from outside Steam or the OpenMouse+ catalog.

1. **Choose your reference game and mouse.** Start the game with your usual settings. Open its profile under **Games** in OpenMouse+. If it isn’t listed, click **Add game or app** and select the game’s own `.exe` file. Select your mouse, open **Performance**, and click **Use this game as reference**.
2. **Capture your usual turn.** Return to the game and make a few short left and right turns at different speeds without aiming down sights. OpenMouse+ compares mouse movement with camera rotation. Once the reference is saved, the profile shows that background matching is on and names the game and mouse.
3. **Launch the next game.** Leave OpenMouse+ running and use the same mouse. When the app recognizes a game without an existing profile for that mouse, matching starts automatically. This includes recognized games outside the catalog. Once the estimate is reliable, the app applies the nearest supported DPI and saves the profile.
4. **Keep playing.** After applying DPI, OpenMouse+ checks a fresh set of turns. Open **Performance → Transfer check** in the game profile to see the reference, measured distance per turn and percentage difference. An error over 5% triggers a warning.
5. **Keep or undo the match.** The profile is saved for the next launch. **Check again** starts another measurement, **Stop checking** leaves the selected DPI in place, and **Undo** restores the previous setting. Profiles from 1.4.1 with a saved measurement and reference can use **Check transfer**. Undo is available for new matches with a recorded previous state.

**Reading the result**

Suppose your reference is **38.10 cm** for a full turn. The second game measures **37.79 cm** after matching. A difference of **−0.8%** means your hand travels **3.1 mm less** for a full turn, so the camera turns slightly faster. A positive difference means the same turn takes more mouse travel.

In games such as Deadlock and Counter-Strike 2, OpenMouse+ can calculate a match from local Steam settings. For other games it compares mouse input with camera motion in the active game window. **The check always uses new turns.** Game screenshots are never stored in the profile.

Matching needs a mouse with readable and writable DPI. If you see too few samples, face a scene with stationary landmarks and turn both ways at hip fire. Zoom, camera acceleration and blocked window capture can interfere. An inconclusive check leaves the applied DPI unchanged.

## Project

OpenMouse+ is an independent fork of OpenMouse Desktop 1.4.0 with selected driver and feature updates from later releases. Windows updates come from this repository and downloads are verified with SHA-256. [Build instructions](../README.md#сборка-из-исходников) · [Upstream project](https://github.com/OpenMouse-Project/Desktop) · [GNU AGPL-3.0-or-later](../LICENSE)
