# When something does not work

The island prints what goes wrong in the terminal it was started from. Start there: `./start`.

| What you see | Why, and what to do |
|---|---|
| Red words at the bottom of the panel | A mistake in the settings, with its line, or Umbriel would not start a program. The last good settings stay in use |
| "one is already running" | End the other one with `./start stop` |
| "this compositor lacks something it needs" | The island needs the Wayland extensions layer shell, viewporter and fractional scale. GNOME has no layer shell |
| Typing does nothing | Look at `./start msg state`. `"keyboard": false` on an open panel means that another window has the keyboard; a click on the panel asks for it again. If it is `true`, look for a message about the keyboard's layout in the terminal |
| It closes by itself | It closes when another window gets the keyboard. `close_after` is how long it waits |
| Two fingers on the touchscreen do nothing more than one | Only the first finger counts |
| Swipes do nothing | "cannot read the touchpad": you may not read it, see [umbriel.md](umbriel.md#swipes). No message: another program may be using the same swipe |
| Windows do not fall | "windows will not pour": Umbriel does not know the effect, see [umbriel.md](umbriel.md) |
| Windows still pour after a crash | `./start` cleans up by itself. If the island was started another way, start it once more and stop it |
| A program is missing | It has no desktop file, or that file hides it, or its name is in `hidden`. New programs appear the next time the island starts |
| "there is no sound output" | There is no PipeWire (with its PulseAudio part) or PulseAudio, or it has no output. The island keeps looking, at most 30 seconds apart |
| "this screen's brightness cannot be set" | There is nothing in `/sys/class/backlight`. That is normal for a desktop computer; a separate monitor is not supported yet |
| "The brightness cannot be set" at the bottom of the panel | logind refused. It only listens to the session in front, and it is not on every system. The terminal says why |
| "chargers are noticed late" | The kernel's announcements cannot be heard, as in some containers. The island then looks once a minute |
| "there is no battery" | There is none in `/sys/class/power_supply`, or it does not say how full it is |
| Music plays and nothing shows | The player does not speak MPRIS (mpv needs the plugin `mpv-mpris`), or it is in `ignore`. `island msg music` says what the island knows |
| No cover | The player names none, or it is on the internet and `curl` is missing or `download_covers` is off |
| The bars stand still while music plays | It plays on another output than the one in use, or `bars = false` |
| "Nothing heard from Wi-Fi" or "from Bluetooth" | NetworkManager or BlueZ is not running, or the computer has no such radio. The terminal says more |
| A device pairs and then disappears | Remove it on the device too, then pair it again. Both sides have to forget the old pairing |
| Two bars at once | Another shell shows its own. Turn one of them off, here with `volume = false` under `[messages]` |
| No notifications, or they look different | Another program receives them: the list behind the bell says so, and `"ours": false` in `island msg state`. The island takes over when that one stops, see [settings.md](settings.md#notifications) |
| A click on a notification opens no window | Its program has none, or has already ended, as `notify-send` does |
| The screen is recorded and there is no mark | The recorder copies it without asking for a share, see [settings.md](settings.md#who-listens-who-watches) |
| The green mark stays although nobody films | A program keeps the camera open. The panel says which one |
| A letter instead of an icon | The program names an icon that is not in your icon theme, "Papirus" or "hicolor" |
| Boxes instead of letters, or no emoji | No installed font has them. The packages are often called `noto-fonts`, `noto-fonts-cjk` and `noto-fonts-color-emoji`. "cannot run fc-match" in the terminal: fontconfig is missing. Emoji fonts of the newest kind (COLR version 1) cannot be drawn yet |
| Dots instead of figures, and no words | It found no font. Put `share/fonts/InterVariable.ttf` back, or set `file` under `[font]` |
| It does not follow the wallpaper | Look at `accent` in `./start msg state`, and at the palette file, see [settings.md](settings.md#how-the-colours-work) |

## Reporting a problem

These help most:

```sh
target/release/island config check
target/release/island msg state
```

`state` contains what is typed in the search field at that moment. Empty it first if that is private.
