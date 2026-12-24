# The island: design

One clock that becomes whatever is needed. Almost nothing outside, everything inside. It is the heart of the desktop: windows fall out of it and are pulled back into it. It replaces Noctalia piece by piece, under Umbriel.

## Decided by the owner
- Umbriel stays. Native code (Rust; C was the other choice), because Quickshell grew to 82 MB where a bare Rust try took 4.
- Touchpad first, gesture heavy, feature rich. Apple-level animation. Graphics chip where needed.
- Loaded into memory at boot, inside the protected 1 GB.
- One design for shell and window manager: the same springs move the island, the windows and the workspaces. Windows bounce on every focus change; workspaces slide and bounce.
- A mode where the island sits on the windows it spawns.
- The panel shrinks when it loses focus.
- Colours come from the wallpaper. Later: wallpaper depth, the clock behind the subject of the picture.
- Umbriel moves over to the new shell slowly, and can call functions in it.
- The island handles everything a shell does, from notifications to, later, locking the screen (24 December).

## Not wanted
Permanent icons, a bar, idle motion, hidden dangers (a live microphone is always shown), memory that grows with features, a second settings file that silently wins.

## Approaches weighed
| Question | Chosen | Why not the other |
|---|---|---|
| Toolkit | bare Wayland, own drawing by the processor | Quickshell: memory. GTK, iced: memory and less control. The graphics chip costs tens of MB in the program itself; Umbriel already does blur and window effects on it |
| Falling windows | the island draws the drop, the window pours open where it lands | changing Umbriel: exact, but a change to carry with every update. Taken up only if the seam shows |
| One program or several | one project, one look, one settings file. The lock, password agent and settings screen run as programs of their own, started by the island when needed | everything in one program: a fault in any part would take down the lock |

## States
Rest (time, privacy marks, at most two exception marks), Hint (hover: date, battery, doors), Message (one item, never takes the keyboard), Panel (one task), Full (settings, lock). Escape steps back one. The time is one object in every state: it travels, it is never swapped.

**Seat.** At home the island hangs at the top middle. It can also perch on the top edge of the focused window and hop to the next one, or only visit a window that has just opened. The panel has a switch for it (the owner's condition for keeping it). Fullscreen windows send it home and hide it, except for privacy marks and critical messages.

**Birth and death of a window.** The island swells, a drop leaves it, falls to the window's top edge and becomes the window, which pours open from the point where the drop landed. Closing runs back up. Never delays the window's own readiness: keys typed go to the window at once.

## Motion
Springs written as Umbriel writes them (damping, stiffness), solved exactly from the clock time, always interruptible, keeping their speed.

| Name | Value | Used for |
|---|---|---|
| bounce | 0.62, 420 | opening, hopping, windows moving, workspaces. The owner's favourite; overrides Apple's advice of no bounce without a flick |
| settle | 0.8, 560 | resizing, a released swipe |
| calm | 1, 800 | closing, messages leaving |
| quick | 1, 1000 | volume, brightness, password |

Content fades out in 60 ms and in over 100 ms. The highlight, the typing line and new results hop: near their place at once, then the last bit as a spring, also from the keyboard. At the end of the list the highlight knocks. No staggered rows (measured not to help). Fingers: one to one, 300 px for a full pull, projected landing, damped ends as in Umbriel. Nothing moves at rest. A reduced-motion switch replaces movement with fades.

## Look
Reserved and professional, poppy and minimal (the owner's words, 23 December).
- Black with a hairline edge. Inter, figures of equal width drawn as shapes, so the time grows without a jump. `style = "dots"` or `look dots` brings the dot figures back.
- One colour: the accent from the picture. It marks the colon, the typing line, the chosen program and how full a bar is, nothing else, unless icons are tinted. Words on it are black or white, whichever reads better. Red only interrupts.
- Everything hangs from two edges, 28 from the sides. Corners fit inside each other: 28 outside, 16 between, 12 inside.
- Few words. Text 15, never below 12. Contrast 7:1 for main text, 4.5:1 for the rest.

## Pointer and choice
- The program under the pointer is the chosen one. The highlight is within half a place of it at once and hops the rest; it never trails (the owner: "it feels like it's chasing you").
- Two fingers over the programs move the choice a row at a time, both ways. Above them they push the island shut.
- Programs show as a list or as icons: the tab Settings, Ctrl+I, or `apps icons` / `apps list`. Names stand under the icons. Icons keep their own colours or take the wallpaper's: the tab Settings, Ctrl+T, or `tint on` / `tint off`. Both choices are remembered.
- From gpui-kit (Apache-2.0) only ideas are used, no code: small scroll movements add up, and a highlight keeps its shape and moves. The island stays on stable Rust.

## Volume, brightness, battery, music (approved 24 December)
The clock stretches sideways into a slim bar and settles back; a card below the clock is a setting. The bar can be dragged. Battery shows outside only when it is plugged in, unplugged or low; inside the open panel it always has its place, top right (the owner: "on the outside i cant see it but inside its sitting right there"). Music shows a small cover and moving bars; the player is on the tab Sound. Each part can be turned off.

| Question | Chosen | Why not the others |
|---|---|---|
| Hearing the volume | the PulseAudio protocol with the crate `pulseaudio`, which PipeWire answers too | `pactl subscribe`: a program that must be installed, that stays behind when the shell crashes, and that answers in the user's language. PipeWire's own library: more code, and C |
| Hearing the brightness | inotify on the backlight's files | the kernel's event socket, as others do: more code and a thread, for the same news |
| Setting the brightness | logind through the crate `rustbus` | the crate `zbus`: 0.9 MB and three threads for one call, against 0.13 MB and none |
| Hearing the charger | the kernel's announcements, and one look a minute without a charger | UPower: one more service that must run, for the same news. Looking every few seconds, as others do: wakes the processor for nothing |
| Reading the battery | a thread | in the loop: reading the level took 22 to 29 ms on the owner's laptop, and a picture has 17 |
| Is it plugged in? | the charger says so | the battery: it notices seconds later, and one held at a limit wavers, which made another shell announce the charger again and again |
| When it is low | 20 and 5%, where UPower also draws the line | more levels: a setting |
| Hearing the players | MPRIS with `rustbus`, on a thread | `playerctl`: a program to install, and one more process that stays behind. Asking every second: wakes the processor for nothing |
| Which player | one that plays, then the one that started last | the one that spoke last: a browser tab that only announces something would take over |
| Going to the program that plays | the window manager brings its window forward, found by process, then by name | asking the player to come forward (MPRIS `Raise`), as others do: on Wayland most have no right to. It is the second choice |
| The bars | the real sound, through four filters, 2 to 3% of one core while seen | invented movement: cheaper, but it keeps dancing in the silence between songs |
| A click on the island while the volume shows | is for the volume | opening the panel: the bar would be impossible to press |
| Several at once | the newest replaces the one before | a queue: news about a volume nobody is touching any more |

## A finger on the touchscreen (24 December)
Asked for by the owner: "the interface must be touch-friendly as well".

| Question | Chosen | Why not the others |
|---|---|---|
| When does a tap count | on lifting, if the finger moved less than 10 points | on touching: no way back, and every movement would start with a click |
| Moving over the programs | the list goes along exactly, with fractions of a row | moving the choice, as two fingers on the touchpad do: the highlight goes against the finger |
| After a flick | glides on and stops at a whole row; a touch stops it | without gliding, long lists take many movements |
| How big are the targets | rows 40, buttons 38 by 76, icons 97 by 80 points; WCAG asks for 24, Apple for 44 | 44 for rows too: one program less in sight. `columns` and the icon view give bigger ones |
| Testing | the function `touch` | no tool can touch a hidden screen |

## Network and Bluetooth (24 December)
| Question | Chosen | Why not the others |
|---|---|---|
| Where | pages in the place of the programs, opened by two words | tiles that are always there: more to see every time, for something used now and then |
| What a page is | other rows for the same list | a screen of its own: every key, finger and test once more |
| Talking to the services | D-Bus on a thread each, started when first asked | `nmcli` and `bluetoothctl`: they can hang, and show passwords to every program |
| Noticing changes | any signal, gathered for a quarter of a second, then one question for everything | following each property: more code, and one missed signal stays wrong |
| A service that is not there | wait until the bus names it, then wish again only what lasts: that somebody looks | asking again every minute: wakes the computer, is late, and a question can start what somebody stopped |
| The number while pairing | two rows, yes and no | a key or the field: no way to answer with a finger |
| A no while pairing | written byte by byte | the library: it cannot send errors, and the device took it for a yes |

## Tabs (24 December)
The owner: "not all controls or buttons should be in one page, separate them cleanly and nicely". Of 57 other shells 49 have tabs or pages. Each page has one job, and the row at the bottom holds nothing but the ways to them.

| Question | Chosen | Why not the others |
|---|---|---|
| Where | at the bottom, a sign above a name | at the top: the clock is there. Signs alone: people have to guess |
| How wide | all the same, always | the open one wider: everything beside it moves, and in FluxIsland the light behind it ran late for that reason |
| What moves | one quiet light behind the open tab, on the spring of the highlight. The page itself is there at once | pages that slide: something to wait for, many times a day |
| Changing by pointing | no | in Isle it is a setting, and off: a pointer on its way elsewhere changes the page |
| Swiping | over the tabs, one page for each movement | over the list: that is what scrolls it |
| The player | on the page Sound, above the outputs, also when nothing plays | on every page: the panel was higher with music than without |

## Notifications (24 December)
Learned from 53 other shells and the specification (1.3). One at a time, out of the clock; everything else waits or is in the list.

| Question | Chosen | Why not the others |
|---|---|---|
| Who receives them | the island is the server, and waits in line while another one is | listening beside another server: senders ignore its answers, so no button works |
| When | at the next pause in what you do, 8 seconds at most | at once: movement at the edge of sight takes your attention in the middle of a word |
| Several | the newest few one after another, the rest in the list | a stack: half the screen after one busy minute |
| How long | 5 seconds, longer for long texts, 10 at most; the sender may choose between 3 and 10 | what the sender wants: some want a minute |
| A question | stays, and steps aside for others | in the list after a while: the sender waits for ever |
| After its time | can still be clicked in the list, and the sender hears "closed" only when you are done with it | closed at once, as the shortest reading of the specification has it: every late click would lead nowhere |
| A click | tells the sender, and the window manager brings its window forward | only telling the sender: on Wayland it may not come forward by itself |
| While the volume shows | the message waits underneath and its time stands still | beside each other: two things at once |
| Pushing it away | it folds back into the clock under the finger | flying off the screen: it came from the clock |
| Do not disturb outside | nothing to see | a sign beside the time: the owner wants the outside empty |

## Letters and emoji (24 December)
| Question | Chosen | Why not the others |
|---|---|---|
| A letter Inter lacks | the system's font for that script, looked for when it is first needed | shipping fonts: Japanese alone is 30 MB |
| Asking the system | the program `fc-match`, about 12 ms, on a thread | its library: stays in memory for a question asked a few times |
| Reading such a font | mapped, so only the parts in use are read | loading: 30 MB for one Japanese song title |
| Chinese characters | shapes of the region the text belongs to, else of the user's language | what fontconfig prefers: it gave Korean shapes for Japanese |
| Emoji nobody has | left out | a box: says nothing |

## Every function has a name
Whatever a key, click or swipe does is a named function: `island msg open`. The same list feeds the search, so everything can be found without remembering a gesture. Umbriel's keys, corners and events call these with `island msg`, which writes one line to a socket.

## Settings
One file holding only changes, watched. A broken file keeps the last good settings and the panel says which line is wrong. The settings screen, once there is one, edits the same file and keeps its comments. Everything a person may want different is a setting from the start.

## Made for others too
The owner wants other people to have no problems with it: code that is easy to read and change, a map of it in code.md, every setting explained where it is set, and tests anyone can run.

## Limits it is tested against
Whole island at rest under 25 MB with everything on; no growth beyond 5 MB after 50 openings; 99% of moving frames under 17 ms; nothing drawn at rest except once a minute; key to picture under 50 ms; ready in under 100 ms.
The memory limits are goals set from the 4 MB try, not measurements.

## Order of the move from Noctalia
1. Island beside Noctalia: clock, panel, launcher, swipes, sitting, falling windows.
2. Volume, brightness, music, battery, network, Bluetooth. Umbriel's keys move over one at a time.
3. Wallpaper, colours, templates for the other programs.
4. Notifications (done), clipboard, night light, tray. Noctalia's bar goes.
5. Settings screen.
6. Lock and password agent, tested on the server first.
7. Noctalia is removed. Then wallpaper depth.
Each step can be undone alone, and Noctalia stays installed until the end.
