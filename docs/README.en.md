# OpenMouse+

**OpenMouse+ is a Windows app for configuring gaming mice and keyboards.** Remap buttons, change polling rates and lighting, and give each game its own device settings. The overview shows connected devices, battery level and active DPI. Sensitivity matching helps keep your mouse travel consistent when you switch games.

**[Download for Windows x64](https://github.com/markwhite7881-cpu/OpenMouse-Plus/releases/latest/download/OpenMouseStudioSetup.exe)** · [Release notes](https://github.com/markwhite7881-cpu/OpenMouse-Plus/releases/latest) · [Русский](../README.md)

![OpenMouse+ device overview on Windows](showcase/overview.png)

## What you can configure

| Area | What you can do |
| --- | --- |
| Mouse | Set DPI steps and polling rate, remap buttons and adjust lighting. Compatible models also offer lift-off distance, surface settings and onboard profiles. |
| Keyboard | Remap keys, switch layout layers, record macros and adjust lighting. Compatible magnetic keyboards also offer per-key actuation and Rapid Trigger thresholds. |
| Game profiles | Use one polling rate and lighting preset for a shooter and another for the desktop. Profiles can apply when a game launches and restore your desktop settings when it closes. You can also add a game by selecting its executable. |
| Sensitivity matching | Choose a reference game and save your usual mouse travel per turn. OpenMouse+ matches DPI in other recognized games, including titles outside Steam and the catalog. |
| USB map | Trace a mouse or receiver back to its controller, spot intermediate hubs, compare ports and copy a connection report. |
| Plugins and notifications | Show your mouse, DPI, polling rate and battery on stream with the OBS overlay. Discord Rich Presence can display your mouse and current game. Monitor battery level in the Windows tray and enable low-battery alerts. |

Available controls depend on your model. Look it up under **Supported devices**, then select it in **Overview**. The app is available in English and Russian. [MAD60 HE editor guide](mad60-he.md)

## Interface

Click a screenshot to view the full-size tab. These Windows screenshots show the Russian interface.

| Mouse settings | Keyboard editor |
| --- | --- |
| [![DPI and mouse details](showcase/mouse.png)](showcase/mouse.png) | [![Key layout and assignments](showcase/keyboard.png)](showcase/keyboard.png) |

| Games | USB map |
| --- | --- |
| [![Game library and profiles](showcase/games.png)](showcase/games.png) | [![Devices, hubs and controllers](showcase/usb.png)](showcase/usb.png) |

| Plugins | Settings |
| --- | --- |
| [![OBS overlay and Discord status](showcase/plugins.png)](showcase/plugins.png) | [![Appearance and application settings](showcase/settings.png)](showcase/settings.png) |

## Match mouse sensitivity across games

Pick a game where aiming feels comfortable. OpenMouse+ saves how far you move your mouse for a full horizontal turn, then finds a DPI setting that gives you close to the same travel in other games. Your reference can be a game from outside Steam or the OpenMouse+ catalog.

1. **Choose your reference game and mouse.** Start the game with your usual settings. Open its profile under **Games** in OpenMouse+. If it isn’t listed, click **Add game or app** and select the game’s own `.exe` file. Select your mouse, open **Performance**, and click **Use this game as reference**.
2. **Capture your usual turn.** Return to the game and make a few short left and right turns at different speeds without aiming down sights. OpenMouse+ compares mouse movement with camera rotation. Once the reference is saved, the profile shows that background matching is on and names the game and mouse.
3. **Launch the next game.** Leave OpenMouse+ running and use the same mouse. When the app recognizes a game without an existing profile for that mouse, matching starts automatically. This includes recognized games outside the catalog. Once the estimate is reliable, the app applies the nearest supported DPI and saves the profile.
4. **Check the result.** In the new game’s profile, **Previous match** shows the DPI and the resulting distance per turn. The profile applies automatically on the next launch. Your desktop settings return when you exit.

**Worked example.** In the first game, **1600 DPI** gives you **38.10 cm** per turn. At the second game’s current sensitivity, the nearest supported step is **1100 DPI**, giving **37.79 cm** per turn. Your hand travels just **3.1 mm** less over a full rotation.

For **Deadlock and Counter-Strike 2**, OpenMouse+ can also read local Steam settings and calculate sensitivity directly when those settings are available. Other games use the camera-based measurement.

Matching requires a mouse with readable and writable DPI. If a measurement stalls, face a scene with stationary landmarks and turn both ways at hip fire. Zoom and camera acceleration can interfere. While measurements disagree, the current DPI stays in place.

## Project

This independent fork is based on OpenMouse Desktop 1.4.0. Windows updates come from this repository and downloads are verified with SHA-256. [Build instructions](../README.md#сборка-из-исходников) · [Upstream project](https://github.com/OpenMouse-Project/Desktop) · [GNU AGPL-3.0-or-later](../LICENSE)
