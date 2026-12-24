# The code

Plain Rust, no framework. `main.rs` waits until something happens, `app.rs` changes the state, `view.rs` draws it. If you read those three, you know how it works.

```
 screen, pointer, keyboard ── wayland.rs ─┐
 touchscreen ──────────────── touch.rs ───┤
 touchpad ─────────────────── fingers.rs ─┤
 windows ──────────────────── umbriel.rs ─┼─▶ app.rs ──▶ view.rs ──▶ paint.rs ──▶ sheet.rs ──▶ screen
 keys and scripts ─────────── control.rs ─┤    state      what goes     shapes       memory the
 sound server ─────────────── sound.rs ───┤
 backlight ────────────────── brightness.rs┤
 battery, charger ─────────── battery.rs ─┤
 music players ────────────── players.rs ─┤
 notifications ────────────── post.rs ────┤
 the sound itself ─────────── bars.rs ────┤
 microphone, camera, screen ─ watched.rs ─┤
 settings, wallpaper ──────── watch.rs ───┘               where                      screen reads
```

## The files

| File | What is in it |
|---|---|
| `main.rs` | Command line, start, and the loop that waits |
| `app.rs` | The island: its state and everything it can do |
| `view.rs` | What it looks like. Changes nothing |
| `layout.rs` | Sizes and places on the panel, for drawing and for clicks |
| `theme.rs` | Colours, from the wallpaper and the settings |
| `motion.rs` | The springs of the island: what moves |
| `spring.rs` | How one spring moves |
| `config.rs` | The settings, their checks, and what is remembered |
| `control.rs` | The functions with names, and the socket they are called through |
| `message.rs` | What is shown for a moment, and until when |
| `levels.rs` | Volume, brightness and battery: hearing, showing, changing |
| `sound.rs` | Talks with the sound server, on a thread of its own |
| `outputs.rs` | Where the sound can come out: which outputs are worth showing, their names, choosing one |
| `brightness.rs` | Reads and sets the backlight |
| `battery.rs` | Hears the charger and reads the battery, on a thread of its own, and decides what is news |
| `music.rs` | Music beside the clock, small on every tab, and large on the tab Sound: showing it, and what clicks and swipes do |
| `players.rs` | Hears the players and tells them what to do, on a thread of its own. Which one is shown, and which reports to believe |
| `cover.rs` | Fetches the cover and makes it small, on a thread |
| `bars.rs` | Listens to the output and turns the sound into four numbers, only while they can be seen |
| `notice.rs` | The rules for notifications: which one shows, which wait, which are kept, and what their senders hear. Only rules, so all of it is tested without a screen |
| `post.rs` | The notification server on the bus, on a thread of its own: reads messages from strangers, with limits on everything |
| `card.rs` | One notification: its texts cut, its places, and how it is drawn |
| `notices.rs` | Notifications on the island: showing them, clicks and fingers, the list, Do not disturb |
| `session.rs` | Lock, sleep, log out, restart, shut down: what is possible, asking twice, and seeing that the screen is locked |
| `chime.rs` | The sound at a timer's end: made here or read from a WAV file, on a thread that lives as long as it rings |
| `timer.rs` | Timers: reading what was typed, counting while the computer sleeps, the rows, the line, and saying the end |
| `calendar.rs` | The month of days, and how far away a day is |
| `watched.rs` | Who uses the microphone or a camera, or sees the screen, on a thread of its own. What must not count |
| `pipewire.rs` | The small part of PipeWire's protocol that says who gets pictures |
| `users.rs` | What the island does with them: marks, names, the way to their windows |
| `page.rs` | The pages of the panel: which rows there are, what they do, and the field for a password |
| `whose.rs` | Which window belongs to a program known only from the bus: by its process and its parents, else by name |
| `radios.rs` | Network and Bluetooth: hearing both, and their functions |
| `network.rs` | Talks with NetworkManager, on a thread: what is in range, joining, wrong passwords |
| `bluetooth.rs` | Talks with BlueZ, on a thread: devices, pairing with a number to compare |
| `bus.rs` | What those two share: the system's bus, plain values, a thread that tells only what changed |
| `picker.rs` | Search and choice |
| `apps.rs` | Finds programs, and ranks them for a search |
| `icons.rs` | Finds, draws, tints and keeps icons |
| `clock.rs` | Time and date |
| `pull.rs` | Is this swipe for us, and should the island open? |
| `seat.rs` | Where the island sits, and the path of a falling drop |
| `umbriel.rs` | Talks with the window manager |
| `wayland.rs` | Events from the screen. The keys are here |
| `fingers.rs` | Swipes from the touchpad |
| `touch.rs` | A finger on the touchscreen: tap, pull, the list, bars, songs |
| `watch.rs` | Notices changed files |
| `screens.rs` | Which screen it is on: along to the one in use, and on to another one, or wait, when it goes away |
| `sheet.rs` | A piece of screen to draw on |
| `paint.rs` | Shapes and pictures |
| `text.rs` | Fonts, words and figures |
| `font.rs` | Which font file, and the system's fonts for letters it lacks |

`umbriel/pour` is the effect that lets windows pour open. It runs inside Umbriel.

## Good to know

- **Points and pixels.** All sizes are in points. Only `paint.rs`, `text.rs`, `icons.rs` and `sheet.rs` know about pixels: points times the screen's scale.
- **When it draws.** `App::draw` is called after every change. While something moves, the screen asks for each next picture. When all springs are at rest nothing is drawn, until the next minute.
- **Time.** Springs are solved from the clock and not from frame to frame, so a late picture is still right. That is why most things take a `now`.
- **Hop, do not glide.** The highlight is within half a place of its goal at once and springs the rest (`Spring::hop`). When it glided, it felt like it was chasing you.
- **Red and blue.** The screen wants blue first. `paint.rs` and `icons.rs` swap them; everywhere else a colour is red, green, blue.
- **A finger does not hover.** Everything has to work without it. A tap counts on lifting, and `way` in `touch.rs` decides once what a moving finger does.
- **Never wait.** Icons are drawn on a thread of their own, and Umbriel gets at most a fifth of a second to answer. Anything slow belongs on a thread too.
- **Old news.** After the island sets a volume, the server may still tell about the one before. `Sound::read` and `Brightness::read` say nothing until their last wish is done, or the bar would jump back. Music players are worse: they answer late and announce half a song. `Known::learn` in `players.rs` holds all the rules for that, each with a test.
- **Letters our font lacks.** `text.rs` cuts a line where the font changes, and `font.rs` asks fontconfig on a thread, once for each script. Until the answer those letters are left out, then everything is drawn again. So a width can change: whoever keeps one looks at `App::collect_fonts`.
- **So is a notification.** `post.rs` cuts texts, checks a picture's sizes before it takes memory, and answers only the program that sent it. Neither the log nor `island msg state` ever has a word of what they say.
- **One place decides.** Volume, panel, film and finger all want a notification out of the way. None of them moves it: `show_card` in `notices.rs` works out where it belongs, on every turn of the loop.
- **A cover's address is a stranger's.** Any web page can name one. `cover.rs` only fetches over https, only from the open internet and never from this computer or the home network, with limits on size and time.
- **Saying no over D-Bus.** rustbus 0.19 cannot send errors: they arrive as a yes. `Bus::refuse` writes them itself. It also ignores `DBUS_SYSTEM_BUS_ADDRESS`; always connect with `bus::system`, or a test reaches the real radios.
- **One of each device.** The compositor tells again what there is whenever a keyboard, mouse or touchscreen comes or goes. Taking the mouse each time made every click count twice.
- **Memory.** Limits are in [design.md](design.md). The tests measure it.

## How to

**Change how something looks:** `view.rs`. Sizes are in `layout.rs`, colours in `theme.rs`.

**Add a key:** a line in `App::key` in `wayland.rs`.

**Add a function:** a line in `FUNCTIONS` and a branch in `try_call`, both in `control.rs`. Keep the work itself in a method of `App`, so a key and a click can use it too.

**Add a setting:**
1. a field with a comment in its group in `config.rs`, and its default in `impl Default`;
2. if some values make no sense, a check in `Config::problem`;
3. a line with a short explanation in `config/default.toml`. A test fails if this file and the defaults differ;
4. use it. `App::reload_config` runs when the file changes; if your setting needs more than a new picture, do that there.

**Add something that moves:** a spring in `motion.rs`. Add it to the lists in `all` and `tick`, so it moves and keeps the pictures coming.

**Add a page to the panel:** a name in `Page`, its rows in `page_rows` and its hint in `field_hint`, all in `page.rs`, a key in `wayland.rs`, a word in `Switch` in `layout.rs`. A row says what Enter does with its `Act`. Choosing, scrolling, searching and fingers are there already.

**Show something new for a moment:** a kind in `message.rs`, a source that wakes `wait_and_act` in `main.rs` (a file descriptor, never a timer), a method like `App::hear` in `levels.rs` that calls `show_level`, and its symbol in `view.rs`. The first value after the start is not a change, so do not show it.

**Add something else to the panel:** the picker is the example. State and logic in a file of their own with tests (`picker.rs`), drawing in `view.rs`, places in `layout.rs`, actions in `app.rs`.

Then run `nix-shell --run 'cargo fmt && cargo clippy && tests/all'`.

## Style

Say what a thing is in plain words, short. Comments explain why, or what a number means. One file has one job. Everything without a screen in it gets a unit test beside it; everything with a screen gets a line in `tests/`.
