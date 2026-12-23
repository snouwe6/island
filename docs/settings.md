# Settings

The settings are in `~/.config/island/config.toml`. [config/default.toml](../config/default.toml) lists every one of them with its default and what it does; `island config` prints the same list.

- **You only need the lines you change.** An empty or missing file means all defaults.
- **Saving is enough.** The island notices and follows without a restart.
- **A mistake is harmless.** The last good settings stay, and the bottom of the panel says which line is wrong. `island config check` says it in the terminal.

`island` here is `target/release/island`. For another settings file, set `$ISLAND_CONFIG`.

## Examples

Icons without names, more of them:

```toml
[apps]
view = "icons"
names = false
columns = 6
```

Calm: no bouncing, nothing falls:

```toml
[motion]
reduce = true

[behaviour]
pour = false
```

Livelier: slower springs that swing further:

```toml
[motion]
open = [0.45, 300]
highlight = [0.35, 1600]
```

As much of the wallpaper as possible:

```toml
[colours]
background_tint = 0.12
grey_tint = 1.0
icon_tint = "wallpaper"
```

Your own colours, whatever the wallpaper is:

```toml
[colours]
source = "fixed"
accent = "#7aa2f7"
background = "#1a1b26"
```

A light island:

```toml
[colours]
background = "#f5f3ef"
```

## How the colours work

The island has one accent. It marks the colon, the typing line and the chosen program.

The accent comes from the wallpaper's palette, a JSON file. By default that is the one Noctalia writes, `~/.config/noctalia/palettes/Wallpaper.json`. Any program can take its place: let it write this, and put the file's name in `palette`.

```json
{
  "dark": {
    "primary": "#93acbd",
    "secondary": "#547995",
    "tertiary": "#f0ece6",
    "on_surface": "#f7f5f4",
    "on_surface_variant": "#83a0b2"
  }
}
```

`accent_from` chooses between the first three. The last two colour the text, as much as `grey_tint` allows. What is missing comes from the settings.

Whatever the colours are, text stays readable. A colour that is too close to the background is moved towards white or black until it has enough contrast: 7 to 1 for main text, 4.5 to 1 for side text, 3 to 1 for the accent.

**Tinted icons** keep their shape and shading, in shades of the accent: dark parts become a deep accent, light parts a pale one. `icon_tint_strength = 0.5` leaves half of their own colours. The chosen icon always shows its own colours, because a tint would disappear on the accent behind it.

## "last"

`view`, `icon_tint` and `place` are `"last"` by default: the island opens the way you left it. It remembers that in `~/.local/state/island/last.toml`. Any other value always starts that way; Ctrl+I, Ctrl+T and Ctrl+P still work until the next start.

## Where the clock stays

| `place` | On the panel | What it does |
|---|---|---|
| `"follow"` | Follows windows | Sits on the window in use, so it moves when you change window or workspace. This is how it starts |
| `"visit"` | Visits new windows | Stays at the top. When a window opens it sits on it for `visit_time` seconds and goes home |
| `"top"` | Stays at the top | Never moves |

The panel itself stays where it is while it is open. A new choice shows when it closes.

## Springs

Everything that moves is a spring, written as `[damping, stiffness]`:

- **damping** 1 arrives without passing its goal. 0.62 passes it by 8%. Below 0.3 it swings for long.
- **stiffness** is the pull. Four times as stiff is twice as fast.

`speed` changes all of them together, and `reduce = true` sets every damping to 1.
