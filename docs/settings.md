# Settings

The settings are in `~/.config/island/config.toml`. [config/default.toml](../config/default.toml) lists every one of them with its default and what it does; `island config` prints the same list.

- **You only need the lines you change.** An empty or missing file means all defaults.
- **Saving is enough.** The island notices and follows without a restart.
- **A mistake is harmless.** The last good settings stay, and the panel says which line is wrong, under the tabs. `island config check` says it in the terminal.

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

Volume as a card below the clock, longer, in small steps:

```toml
[messages]
style = "card"
seconds = 3
step = 2
```

A light island:

```toml
[colours]
background = "#f5f3ef"
```

## How the colours work

The island has one accent. It marks the colon, the typing line, the chosen program, and how full a bar is.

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

## Letters and emoji

The words are in Inter, or in the font you set under `[font]`. Letters it lacks, such as Japanese, Arabic or emoji, come from the fonts of your system, so install one for the languages you read. The Noto fonts are looked at first. Arabic and Hebrew run from right to left.

## "last"

`view`, `icon_tint`, `place` and the `sound` of timers are `"last"` by default: the island opens the way you left it. It remembers that in `~/.local/state/island/last.toml`. Any other value always starts that way; Ctrl+I, Ctrl+T and Ctrl+P still work until the next start.

## Where the clock stays

| `place` | On the panel | What it does |
|---|---|---|
| `"follow"` | Follows windows | Sits on the window in use, so it moves when you change window or workspace. This is how it starts |
| `"visit"` | Visits new windows | Stays at the top. When a window opens it sits on it for `visit_time` seconds and goes home |
| `"top"` | Stays at the top | Never moves |

The panel itself stays where it is while it is open. A new choice shows when it closes.

With several screens the island is on the one in use: go to another one, and after a moment the clock comes along. Open it by a key or a swipe, and it opens in front of you at once. It does not leave while it is open, shows a message or has the pointer on it. To keep it on one screen, write its name: `screen = "DP-1"`, as `umbriel outputs` calls it. While that one is unplugged it is on the one in use.

## Volume and brightness

When the volume or the brightness changes, the clock becomes a bar for a moment, whoever changed it: a key, another program, or a knob on a headset.

| To | Do |
|---|---|
| set it | drag along the bar, or click on it |
| mute | click the loudspeaker |
| change it by a little | two fingers, or the mouse wheel, over the bar. Over the clock it is always the volume; `scroll = false` turns that off |
| bind a key | `island msg volume up`, `down`, `mute`, `40`, or `up 1` for a small step. `brightness` takes the same, without `mute` |

- It goes no higher than 100. If another program went above that, the island shows the number and leaves it.
- Left and right keep their balance. Louder ends the silence of a muted output.
- The brightness never goes below 1%, so the screen cannot go black.
- Over a fullscreen window the bar shows only for the island's own functions, not when something else makes the change.
- `volume = false` or `brightness = false` hides the bar. The functions still work.

## Battery

The open panel always shows how full it is, at the top right: red when it is low, in your accent with a bolt while the charger is in. `battery = false` under `[panel]` takes it away.

The closed island stays only a clock. The battery shows beside the time for a moment, when there is a reason:

| When | How |
|---|---|
| the charger comes or goes | the symbol and how full it is. With the charger in, it has a bolt and your accent |
| it is low, at the levels in `low` | in red, for `low_seconds`. Once for each level, until the charger has been in |
| you ask: `island msg battery` | the same, and the answer in words |

- The last level in `low` also shows over a fullscreen window. `low = []` turns the warnings off.
- An island that starts while the battery is low says so.
- Several batteries count as one, a big one for more than a small one. Those of mice and headsets do not count.
- `battery = false` under `[messages]` keeps all of that quiet. The function still answers.

## Music

While something plays, a small cover and four moving bars stand beside the time. The tab Sound has the player: song, artist, a bar to jump with, and the buttons. On every other tab a small one stands beside the clock: the cover, the song and a button to pause. Nothing moves for it.

| To | Do |
|---|---|
| hear another song | two fingers sideways over the island: to the left for the next one. One movement is one song, however long |
| pause, or jump | the button and the bar on the panel |
| get from the small player to the big one | click its cover or the song |
| go to the program that plays | click the cover or the song's name on the tab Sound, or Ctrl+O anywhere. Its window comes forward, also from another workspace |
| bind a key | `island msg music toggle`, `open`, `next`, `previous`, `play`, `pause`, `jump 60`, or `jump +10` and `jump -10` |
| hear what plays, in a script | `island msg music` |

- It works with every player that speaks MPRIS: browsers, Spotify, mpv with its plugin, and most others. With several, the one that plays goes first, then the one that started last.
- With several windows, like a browser's, it goes to the one with the song in its title, else to the one used last. A player in a terminal leads to that terminal. Without any window the player is asked to show itself, or its program is started.
- After a pause the cover stays `paused_seconds` longer. The player on the tab Sound keeps the song.
- The bars listen to what the output plays, and only while you can see them. Nothing is kept or sent. `bars = false` stops the listening; they then stand still.
- Covers on the internet are fetched with `curl`, over https only. `download_covers = false` leaves them out.
- `ignore = ["firefox"]` leaves a player out. `closed = false` keeps the clock free of music, `panel = false` the open panel, and `everywhere = false` every tab but Sound.
- While a timer runs, its time takes the place of the artist, and a click on the words leads to the timer.

## Notifications

What other programs have to say grows out of the clock, one at a time, and goes back into it. Everything is kept in a list on the tab Messages.

**Taking over.** Only one program can receive notifications. While another one does, such as a shell you still use, the island waits in line and takes over when that one stops. In Noctalia it is `enable_daemon = false` under `[notification]`.

| To | Do |
|---|---|
| go to the program | click the message. Its window comes forward, also from another workspace |
| answer | click a button |
| put it away | the cross, the right mouse button, or push it up or sideways with a finger or two fingers on the touchpad |
| read in peace | leave the pointer on it. It stays, for a minute at most |
| see all of them | the tab Messages, which has a dot when there is something new, Ctrl+M, `island msg notifications open`, or pull a message down |
| put one of the list away | Delete, the right mouse button, or slide it aside |
| clear the list | "Clear all" in the search field, or Ctrl+Delete |
| have peace | "Do not disturb", the first row of the list: for an hour, until you switch it off, or off. Or `island msg notifications quiet 30` for minutes, `quiet on`, `quiet off` |

- A message waits until you have not typed or moved the pointer for `pause` seconds, but not longer than 8. Questions and urgent ones come at once.
- A question has buttons and no time of its own. It stays until it is answered, and steps aside for others meanwhile.
- After a flood only the newest few come out. The rest is in the list.
- Over a fullscreen window only what is urgent shows. Do not disturb also lets questions through, because somebody is waiting.
- A dot beside the time says that something came which you could not see yet. `dot = false` takes it away.
- A click in the first third of a second does nothing: it was meant for what was there before.
- `muted = ["Spotify"]` sends a program's messages straight to the list, by the name it gives itself.
- The list has the last 100 messages, in memory only. Nothing of them is written to the disk, and a restart forgets them.

## Lock, sleep, restart

Type what you want: `lock`, `sleep`, `restart`, `shut down`, `log out`. They stand among the programs, after all others when nothing is typed. Only what this computer can do is there.

- What ends your work asks twice: after the first Enter, click or tap the row says "Again to restart". Four seconds later, or when you go elsewhere, it is forgotten. Holding the key down does not count.
- A program that must not be interrupted, such as a backup, is named, and then sleep asks twice too.
- **The screen has to be locked by a program that listens for it** (your lock screen, or swayidle with `lock`). The island looks whether that happened, by logind's `LockedHint`, and says "The screen is NOT locked" when it did not. A lock screen that does not set that hint is reported as not locked, although it is.
- Sleep locks first, and stays awake when that fails, until you press again. `lock_before_sleep = false` under `[session]` turns that off.
- For a key: `island msg session lock`, `sleep`, `hibernate`, `logout`, `restart` or `shutdown`. These do not ask twice.
- `actions = false` takes them out of the list. The functions still work. `hidden = ["Log out"]` under `[apps]` takes one away.

They need logind, which is a part of systemd. Logging out is Umbriel's work.

## Timers

Type a time in the search field: `10 min`, `1h 20m`, `90s`, `5:30`, or with what it is for: `tea 4 min`. After the word `timer` a number alone means minutes.

- While it runs, a thin line under the clock gets shorter. `line = false` under `[timer]` leaves it out.
- The open panel shows how much is left. Click it, or type `timer`, to pause or stop.
- When it is over, a message says so and stays until you have seen it, also when messages are switched to quiet.
- Two soft notes go with it, up to five times, until you put the message away or open the panel. If it ended more than two minutes ago, while the computer slept, there is only the message.
- "Timer sound" on the tab Settings switches the notes off and on. For a sound of your own: `sound = "~/bell.wav"` under `[timer]`, a WAV file with 16 bits. If it cannot be read, the two notes play, and the terminal says why.
- Several can run. You see the one that is over first.
- The time the computer sleeps counts. If one ended meanwhile, you hear of it on waking; a timer does not wake the computer.
- A restarted island goes on with them, a restarted computer does not.

For a key: `island msg timer 25 min focus`, and `island msg timer stop`, `pause` or `resume`, with the name if there are several.

## Calendar

Click the date on the panel, or the tab Calendar, or press Ctrl+D. The field says how far away the chosen day is: "Friday 1 January 2027, in 8 days".

| To | Do |
|---|---|
| choose a day | point at it, or the arrows |
| see another month | Page Up and Down, two fingers or a finger over the days, the arrows in the field, or a click on a pale day |
| come back to today | Home, Enter, or a click on the date |

- Today has a ring while another day is chosen.
- `week = "sunday"` under `[clock]` begins the weeks on Sunday.
- It knows no appointments. Those would need an account somewhere.
- On a panel lower than 376 the days would be too small, so the tab is left out.

## Who listens, who watches

While a program uses the microphone or a camera, or gets to see the screen, the island shows it, whatever else it is doing. Over a fullscreen window only the marks are there, and clicks go through them.

| Mark | Meaning |
|---|---|
| orange microphone | something listens to the microphone |
| green camera | something has a camera open |
| purple screen with an arrow | the screen, or a part of it, is being shared |

- The open panel names the programs under the time. A click goes to the program's window, where you can stop it. With more than three, the last one says how many others there are.
- `island msg watched` says it in words, `island msg watched go NAME` goes to the window.
- `camera = false` under `[watched]` leaves a kind out, `ignore = ["Sound recorder"]` a program.
- Recording what the speakers play does not count, and neither does a call that has paused.

**What it cannot see.** Programs that copy the screen without asking for a share: `wf-recorder`, `grim`, Sunshine with `capture = wlr`. Only the window manager knows of those, and Umbriel does not tell. Also not a camera opened by a program of another user, and not what a program does with a recording. No mark means that nobody uses the ordinary ways, not that nobody can.

## A finger on the screen

| To | Do |
|---|---|
| open it | tap the clock, or pull it down |
| shut it | push up from above the programs, or tap elsewhere |
| go through the programs | move the list. A flick lets it glide, a touch stops it |
| start one | tap it. Slide away before lifting, and nothing starts |
| go to the program that plays | tap the cover or the song's name |
| go to the program that listens or watches | tap its name under the time |
| set the volume, the brightness, or where the song is | hold the bar and move |
| hear another song | sideways over the clock or the player |
| put a notification away | push it up or sideways. It folds under your finger; a short push lets it come back |
| see all notifications | pull one down |

There is no keyboard on the screen yet, so searching needs a real one. On a device without any keyboard only pushing up shuts the panel.

## Tabs

One page for each thing: programs, sound, networks, Bluetooth, messages, the calendar, and what you may want to change.

```toml
[panel]
tabs = ["programs", "sound", "wifi", "bluetooth", "messages", "calendar", "settings"]
```

- Leave out what you do not need, and put them in your own order. The programs are always there.
- A page without a tab still opens with its key or `island msg page wifi`.
- `pages = false` takes the whole row away.
- Click or tap one, swipe over them, Ctrl+Tab and Ctrl+Shift+Tab, or Ctrl+1 to Ctrl+9. Escape goes back to the programs.
- On a narrow panel only the signs show.

## Network and Bluetooth

The tabs Wi-Fi and Bluetooth open a page each: the networks around, or your devices. A page is a list like the programs, so arrows, typing, two fingers, the pointer and a finger work the same.

| To | Do |
|---|---|
| open a page | click its tab, Ctrl+N for networks, Ctrl+B for Bluetooth, or `island msg page wifi` |
| turn the radio on or off | Enter on the first row |
| join or leave, connect or disconnect | Enter on the row |
| give a password | type it when the field asks, then Enter. It shows as dots |
| pair a new device | Enter on it, and compare the number with the one on the device |
| go back | Escape, or the first tab |

- Networks and new devices are only searched for while their page is open.
- When NetworkManager or BlueZ restarts, the page fills again by itself and goes on searching. The island never starts them: a service you stopped stays stopped.
- A password goes straight to NetworkManager. The island does not keep it, and `island msg state` does not tell it. Closing the panel forgets what was typed.
- An open network with the name of one you know with a password is shown as another one, and is never joined by itself.
- Company networks (802.1X) and hidden ones have to be set up elsewhere once; then they can be joined here.

They need NetworkManager and BlueZ. Everything is also a function, for scripts: `island msg wifi` and `island msg bluetooth` say how it is, and `island msg help` lists the rest. `island msg wifi password` asks for the password, because the words of a command can be read by everybody on the computer.

## Where the sound comes out

The tab Sound, Ctrl+S or `island msg page sound` lists what is connected. Enter, a click or a tap chooses, and what plays moves along. The page stays open, so you can try another.

- The first row is the volume. Drag its bar, or press Left and Right; Enter or a click on its sign mutes.
- Empty sockets are left out. A screen has its own name, if it tells it.
- A Bluetooth headset says how full it is, if it tells BlueZ.
- While headphones are in use the volume bar has headphones instead of a loudspeaker.
- `island msg output` lists them, `output NAME` chooses, `output next` goes round: good for a key.
- Many laptops switch the speaker off while something is in the headphone socket. It is not in the list then.
- A program that was given an output of its own, for example in pavucontrol, keeps it.

## Springs

Everything that moves is a spring, written as `[damping, stiffness]`:

- **damping** 1 arrives without passing its goal. 0.62 passes it by 8%. Below 0.3 it swings for long.
- **stiffness** is the pull. Four times as stiff is twice as fast.

`speed` changes all of them together, and `reduce = true` sets every damping to 1.
