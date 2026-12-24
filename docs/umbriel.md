# The island and Umbriel

## Windows that fall out of it

The island draws a drop that falls to where a new window will be. From there the window pours open, and that part is an effect inside Umbriel. Add it to `~/.config/umbriel/config.toml`:

```toml
[include]
files = ["/path/to/island/umbriel/pour/effect.toml"]
```

If you already have an `[include]`, add the file to its list. Keep `effect.toml` and `shader.glsl` in the same folder.

While the island runs, it tells Umbriel to use this effect for opening and closing windows. It does that for the session only and never writes to your files. When the island stops, Umbriel has its own animations back. `pour = false` under `[behaviour]` turns it off.

## Keys

A key can call any of the island's functions. For example, in Umbriel's settings:

```toml
[keybinds]
"Mod+Space" = "spawn /path/to/island/target/release/island msg toggle"
```

A path with a space in it needs quotes: `"spawn '/home/me/my code/island' msg toggle"`.

Volume and brightness, also while the screen is locked:

```toml
"XF86AudioRaiseVolume" = { action = "spawn /path/to/island/target/release/island msg volume up", allow_when_locked = true }
```

Music. Bind both of the first two: many headsets send `Pause` and not `Play`.

```toml
"XF86AudioPlay" = { action = "spawn /path/to/island/target/release/island msg music toggle", allow_when_locked = true, repeat = false }
"XF86AudioPause" = { action = "spawn /path/to/island/target/release/island msg music toggle", allow_when_locked = true, repeat = false }
"XF86AudioNext" = { action = "spawn /path/to/island/target/release/island msg music next", allow_when_locked = true, repeat = false }
"XF86AudioPrev" = { action = "spawn /path/to/island/target/release/island msg music previous", allow_when_locked = true, repeat = false }
```

`island msg help` lists the functions. They answer `ok`, or `error:` with a reason and exit code 2. Exit code 1 means the island is not running.

`island msg state` answers in JSON, for scripts and other bars.

## Start with the session

```toml
[general]
autostart = ["/path/to/island/target/release/island"]
```

## Swipes

The island reads four-finger swipes from the touchpad itself, beside Umbriel, so it can follow the fingers exactly. This needs permission to read the touchpad, which on most systems means that you are in the `input` group. Without it, everything still works by click and key.

Another program must not use the same swipe. `./start` pauses libinput-gestures while the island runs. If Umbriel itself uses four fingers down, change one of the two; `fingers` under `[behaviour]` is the island's.
