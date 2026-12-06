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
| Sensitivity matching | Pick a familiar game as your reference. The app finds the nearest supported DPI for the next game based on how far you move your mouse for a full turn. |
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

## From Deadlock to another game

1. **Save your reference turn.** Keep your usual sensitivity in Deadlock. Open **Games → Deadlock** in OpenMouse+, select your mouse and click **Use this game as reference** under **Performance → Match sensitivity**. The reference is the distance this mouse travels for a full horizontal turn. You don’t need a ruler or a game-specific coefficient.
2. **Let the app establish the reference.** OpenMouse+ can read Deadlock’s saved Steam settings locally. If they are unavailable, switch to the game and make a few short left and right turns at different speeds without aiming down sights. The profile will show that background matching is on and name the reference game and mouse.
3. **Launch the next game.** Leave OpenMouse+ running. For CS2 it can also read the saved Steam settings. For a recognized game outside Steam or the catalog, it compares mouse movement with camera rotation in the foreground window. Play at hip fire and turn normally. You don’t have to add a profile or start each match by hand.
4. **Read the result.** Once it has a reliable estimate, OpenMouse+ applies the nearest supported DPI immediately and saves the game profile. **Previous match** shows the DPI and the resulting travel per turn. On the next launch the profile applies automatically. When you exit the game, your desktop settings return.

**Example.** At **1600 DPI** in Deadlock, the reference mouse needs **38.10 cm** to complete one turn. For the CS2 settings in this example the nearest supported step is **1100 DPI**, which gives **37.79 cm** per turn. The difference is **3.1 mm over a full rotation**. Your own result depends on both games’ settings and your mouse’s supported DPI steps.

If visual matching hasn’t finished, face a scene with recognizable stationary details and turn in both directions. While measurements disagree, the app keeps the current DPI.

Automatic matching requires a mouse with readable and writable DPI. The reference describes a horizontal hip-fire turn. Camera acceleration, zoom and scenes without visible landmarks can prevent a reliable measurement.

## Project

This independent fork is based on OpenMouse Desktop 1.4.0. Windows updates come from this repository and downloads are verified with SHA-256. [Build instructions](../README.md#сборка-из-исходников) · [Upstream project](https://github.com/OpenMouse-Project/Desktop) · [GNU AGPL-3.0-or-later](../LICENSE)
