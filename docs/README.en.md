# OpenMouse+

**Keep your mouse travel consistent across games.** Pick a game where your aim feels right. OpenMouse+ then adjusts mouse DPI for other games to match the physical distance you move for a full turn. This also helps if you prefer high desktop DPI and a game's lowest sensitivity still feels too fast.

**[Download for Windows x64](https://github.com/markwhite7881-cpu/OpenMouse-Plus/releases/latest/download/OpenMouseStudioSetup.exe)** · [Release notes](https://github.com/markwhite7881-cpu/OpenMouse-Plus/releases/latest) · [Русский](../README.md)

![OpenMouse+ device overview on Windows](showcase/overview.png)

## From Deadlock to another game

1. **Save your reference turn.** Keep your usual sensitivity in Deadlock. Open **Games → Deadlock** in OpenMouse+, select your mouse and click **Use this game as reference** under **Performance → Match sensitivity**. The reference is the distance this mouse travels for a full horizontal turn. You don’t need a ruler or a game-specific coefficient.
2. **Let the app establish the reference.** OpenMouse+ can read Deadlock’s saved Steam settings locally. If they are unavailable, switch to the game and make a few short left and right turns at different speeds without aiming down sights. The profile will show that background matching is on and name the reference game and mouse.
3. **Launch the next game.** Leave OpenMouse+ running. For CS2 it can also read the saved Steam settings. For a recognized game outside Steam or the catalog, it compares mouse movement with camera rotation in the foreground window. Play at hip fire and turn normally. You don’t have to add a profile or start each match by hand.
4. **Read the result.** Once it has a reliable estimate, OpenMouse+ applies the nearest supported DPI immediately and saves the game profile. **Previous match** shows the DPI and the resulting travel per turn. On the next launch the profile applies automatically. When you exit the game, your desktop settings return.

**Example.** At **1600 DPI** in Deadlock, the reference mouse needs **38.10 cm** to complete one turn. For the CS2 settings in this example the nearest supported step is **1100 DPI**, which gives **37.79 cm** per turn. The difference is **3.1 mm over a full rotation**. Your own result depends on both games’ settings and your mouse’s supported DPI steps.

If visual matching hasn’t finished, face a scene with recognizable stationary details and turn in both directions. While measurements disagree, the app keeps the current DPI.

## Compatibility

Automatic matching requires a supported mouse with readable and writable DPI. Open **Supported devices** to check your model. The reference describes horizontal hip-fire turns. Camera acceleration, zoom and scenes without visible landmarks can prevent a reliable measurement. In that case your existing DPI stays in place.

You can also add a game's executable manually, configure supported devices and explore your USB topology. The [MAD60 HE guide](mad60-he.md) covers the local keyboard editor.

## Interface

Four views of the Windows app using sample devices and profiles. Click a screenshot for the full-size image. The screenshots show the Russian interface.

| **Games** | **Mouse settings** |
| --- | --- |
| [![Installed games and the catalog](showcase/games.png)](showcase/games.png) | [![DPI presets and device details](showcase/mouse.png)](showcase/mouse.png) |

| **USB map** | **Appearance** |
| --- | --- |
| [![USB controllers, hubs and devices](showcase/usb.png)](showcase/usb.png) | [![Theme and accent settings](showcase/settings.png)](showcase/settings.png) |

## Project

This independent fork is based on OpenMouse Desktop 1.4.0. Windows updates come from this repository and downloads are verified with SHA-256. [Build instructions](../README.md#сборка-из-исходников) · [Upstream project](https://github.com/OpenMouse-Project/Desktop) · [GNU AGPL-3.0-or-later](../LICENSE)
