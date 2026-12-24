# The island

A clock at the top of the screen that becomes whatever is needed. Closed, it is only the time. Open, it finds and starts programs. Windows fall out of it and are pulled back into it, and it can sit on the window you are using.

It is made for the [Umbriel](docs/umbriel.md) window manager, in plain Rust with its own drawing: about 8 MB of memory, no processor time at rest.

It is young. So far it has the clock, the program picker, swipes, sitting and falling windows, volume, brightness, battery, music, networks, Bluetooth, notifications, timers, and marks for a microphone, camera or screen in use. [docs/design.md](docs/design.md) says what comes next.

## Try it

You need Umbriel, and Nix for the build tools.

```sh
git clone https://github.com/snouwe6/island
cd island
nix-shell --run 'cargo build --release'
./start
```

Nothing is installed. Ctrl+C or `./start stop` ends it and gives Umbriel its own window animations back. Without Nix, install Rust 1.89 or newer (tested with 1.99), pkg-config, and the development files of libxkbcommon, libinput and udev.

## Use it

| To | Do |
|---|---|
| open it | click or tap it, swipe down with four fingers, or pull it down on a touchscreen |
| find a program | type a few letters |
| choose | arrows, Tab, Page Up and Down, the pointer, or two fingers |
| start it | Enter or a click |
| go to another page | click its tab at the bottom, Ctrl+Tab, Ctrl+1 to 9, or swipe over the tabs |
| switch between list and icons | the tab Settings, or Ctrl+I |
| colour the icons like the wallpaper | the tab Settings, or Ctrl+T |
| choose where the clock stays | the tab Settings, or Ctrl+P: it follows the window in use, visits new windows, or stays at the top. With several screens it is on the one in use |
| change the volume | two fingers over the clock, or the tab Sound |
| set volume or brightness | drag the bar that shows when they change |
| another song | two fingers sideways over the clock while music plays |
| join a network, connect a headset | the tabs Wi-Fi and Bluetooth, or Ctrl+N and Ctrl+B |
| choose where the sound comes out | the tab Sound, or Ctrl+S |
| lock, sleep, restart | type it |
| see the calendar, or how far away a day is | click the date, or Ctrl+D |
| set a timer | type `10 min` or `tea 4 min` |
| pause | the button beside the clock, on every tab |
| jump in a song | the player on the tab Sound; the small cover beside the clock leads there |
| go to the program that plays | click the cover or the song's name on the tab Sound, or Ctrl+O |
| go back | Escape, or click elsewhere, or push it shut with two fingers above the programs |

Every one of these is also a function with a name, for keys and scripts:

```sh
./start msg help
./start msg toggle
```

## Change it

```sh
mkdir -p ~/.config/island
target/release/island config > ~/.config/island/config.toml
```

Every setting is in that file with an explanation. Save it, and the island follows at once.

## Read on

- [Settings](docs/settings.md): ready-made examples, and how the colours work
- [Umbriel](docs/umbriel.md): keys, falling windows
- [When something does not work](docs/troubleshooting.md)
- [The code](docs/code.md): a map, and how to add things
- [Design](docs/design.md): why it is the way it is
- [Tests](tests/README.md)

## Licence

[MIT](LICENSE). The font [Inter](https://rsms.me/inter/) has its own, the SIL Open Font License: [share/fonts/Inter-LICENSE.txt](share/fonts/Inter-LICENSE.txt).

Ideas and small parts come from other shells: [THIRD-PARTY.md](THIRD-PARTY.md).
