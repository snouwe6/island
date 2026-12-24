# Tests

```sh
nix-shell --run tests/all        # everything, about a minute after the first build
nix-shell --run 'cargo test'     # only the ones without a screen, a second
```

The logic has unit tests, at the end of each file in `src/`.

The rest is tested like a person would use it: `tests/run` starts a hidden Umbriel with a screen that exists only in memory, and the tests type, point, swipe and look at the result. They never touch your screen, your settings or your running island. You need Umbriel installed; `nix-shell` brings the rest.

| Test | What it covers |
|---|---|
| `use.py` | typing, losing the keyboard, opening programs, swipes, nonsense, smoothness, memory, rest |
| `touch.py` | pointer and two fingers, over a window that wants the focus too |
| `icons.py` | list and icons, tint, settings and wallpaper that change while it runs, mistakes in the settings |
| `place.py` | following, visiting and staying at the top, and choosing it on the panel |
| `battery.py` | the battery: charger in and out, low, nearly empty over fullscreen, from the start, as a card, switched off. It has a battery of its own |
| `header.py` | the battery on the open panel: always there, its colours, switched off, a computer without one |
| `start.py` | the start script tidies up however the island ends. It needs no screen: everything it calls is a stand-in |
| `levels.py` | volume and brightness: from outside, by function, click, drag and scroll, another output, no sound server, as a card. It has a sound server and a backlight of its own |
| `music.py` | music: cover and bars, two players, late and wrong reports, swipes, the player on the panel, settings. The player (`player.py`), the sound and the cover are its own |
| `goto.py` | from the song to its program: several windows, another workspace, in a terminal, no window at all |
| `seat.py` | keyboards and pointers that come and go: every click and key counts once |
| `finger.py` | a finger on the touchscreen: tap, pull and push, the list, bars, songs, taken away by the compositor |
| `network.py` | Wi-Fi: rows, twins, joining, a wrong password, scanning only while somebody looks, a restarted NetworkManager. python-dbusmock plays NetworkManager |
| `bluetooth.py` | Bluetooth: pairing with yes and no, trust, reasons, a stranger's question, BlueZ stopped and restarted. `devices.py` plays BlueZ |
| `tabs.py` | every way to another page, that the panel stays as it is, the page Settings, and choosing the tabs |
| `pages.py` | networks and Bluetooth, used by a person: joining, passwords, pairing, trouble, news while choosing, with a finger |
| `scripts.py` | emoji, Japanese, Arabic and others, letters that nobody has, no fontconfig. The fonts come with `nix-shell` |
| `session.py` | lock, sleep, restart: asking twice, held keys, a lock that nobody answers, programs in the way. `logind.py` plays logind and only writes down what it hears |
| `timer.py` | timers: typing one, the line under the clock, the sound recorded from speakers that lead nowhere, the seconds on the panel, the message at the end, pausing, and a restarted island |
| `month.py` | the calendar: its doors, keys, pointer and fingers, over the ends of months and years. Python's own dates say what is right |
| `watched.py` | who listens and watches: a real recording, cameras that are plain files, and `shares.py`, which plays PipeWire: paused, gone, restarted, nonsense |
| `playing.py` | what plays, on every tab: the small player beside the clock, its button, where it leads, a finger, a timer and the volume in the same place, settings |
| `two_screens.py` | the island goes along to the screen in use, but not while it is open or being read; a fixed screen |
| `day.py` | everything at once, again and again: no crash, no growing memory, files or threads, stillness at rest. Runs for hours if asked |
| `screens.py` | screens that come and go: on to another one, waiting without any, back again, started without one, another size |
| `marks.py` | the marks for it: beside volume, music and notifications, over fullscreen, with names on the panel, clicks and a finger, settings |
| `outputs.py` | choosing where the sound comes out: page, key, click, finger, function, one that comes and goes, and a stream that really moves; the volume on its own row |
| `again.py` | typing still works after the island restarts |

One test, or your own command, in the hidden screen:

```sh
nix-shell --run 'tests/run python3 tests/touch.py target/release/island'
```

Pictures of the panel in every look, to see a change with your own eyes:

```sh
mkdir -p /tmp/looks
nix-shell --run 'tests/run python3 tests/icons.py target/release/island /tmp/looks'
```

To add a check, put a line `check("what should be true", result)` in one of them. `helpers.py` has the keys, the pointer and the measuring. Watch it fail once before you make it pass.

## By hand

The kernel announces chargers, and no test can pretend to be the kernel. After a change to `battery.rs`: run the island, pull the charger out, and put it back. Both should show within a second.

No tool can touch the hidden screen either. After a change to the touch events in `wayland.rs`: open the island, move the list and shut it, all with a finger.

Every real player has its own habits. After a change to `players.rs`: play something in a browser and in one other player, and try next, pause and a jump.
