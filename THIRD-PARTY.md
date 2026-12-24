# What comes from others

The three projects below are under the MIT licence, which follows once for each. No files were copied; parts of ours were written after theirs.

## kumaUI

https://github.com/Letdown2491/kumaUI. `src/sound.rs`: subscribing to the sound server with only the protocol half of the crate `pulseaudio`, the limit on the length of an answer, and growing pauses between attempts. `src/battery.rs`: hearing the kernel's announcements without a helper program, counting lost ones as ours, a pause between looks, and warning once per level until the charger has been in. `src/players.rs`: one thread that sleeps until a player announces something, and never jumping to the very end of a song. `src/notice.rs`: a question stays, steps aside for passing messages and comes back; every sender hears exactly once how its message ended. `src/main.rs`: giving large blocks of memory back.

    MIT License
    
    Copyright (c) 2026 Letdown2491
    
    Permission is hereby granted, free of charge, to any person obtaining a copy
    of this software and associated documentation files (the "Software"), to deal
    in the Software without restriction, including without limitation the rights
    to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
    copies of the Software, and to permit persons to whom the Software is
    furnished to do so, subject to the following conditions:
    
    The above copyright notice and this permission notice shall be included in all
    copies or substantial portions of the Software.
    
    THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
    IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
    FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
    AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
    LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
    OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
    SOFTWARE.

## yami

https://github.com/Trendorin/yami. `src/brightness.rs`: which backlight to choose, setting it through logind, only the newest of several wishes, and never below one percent. `src/cover.rs`: the check that a cover's address is on the open internet. `src/watched.rs`: hearing from the system when a camera is opened, and then looking who holds it. `src/outputs.rs`: leaving out sockets with nothing in them. `src/session.rs`: asking a second time in the same place.

    MIT License
    
    Copyright (c) 2026 Trendorin and the yami contributors (https://github.com/Trendorin/yami)
    
    Permission is hereby granted, free of charge, to any person obtaining a copy
    of this software and associated documentation files (the "Software"), to deal
    in the Software without restriction, including without limitation the rights
    to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
    copies of the Software, and to permit persons to whom the Software is
    furnished to do so, subject to the following conditions:
    
    The above copyright notice and this permission notice shall be included in all
    copies or substantial portions of the Software.
    
    THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
    IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
    FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
    AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
    LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
    OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
    SOFTWARE.

## PixelPerch

https://github.com/Rover1218/PixelPerch. `src/players.rs`: a report less than 1.5 seconds behind is late, and not a jump.

    MIT License
    
    Copyright (c) 2026 Rover1218
    
    Permission is hereby granted, free of charge, to any person obtaining a copy
    of this software and associated documentation files (the "Software"), to deal
    in the Software without restriction, including without limitation the rights
    to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
    copies of the Software, and to permit persons to whom the Software is
    furnished to do so, subject to the following conditions:
    
    The above copyright notice and this permission notice shall be included in all
    copies or substantial portions of the Software.
    
    THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
    IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
    FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
    AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
    LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
    OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
    SOFTWARE.

## Only ideas, no code

For lock and sleep: Mandara (logind says yes to a lock that nobody hears). For the tabs: omarchy-dynamic-island (all equally wide), FluxIsland (at the bottom, a dot for what is new), Isle (keys and swiping over them), notchee (which ones is a setting). For the calendar: kumaUI (always six weeks, so nothing moves) and Howard Hinnant's description of how to count days. For timers: Atoll (time asleep counts, a finished one hides no other), Alnyz's dynamic-island (rounding up), FluxIsland (no blinking while paused), Ripple (a bell made in code, without a click at either end), omarchy-dynamic-island (ringing a few times until it is seen), Crest (none for a timer that ended long ago), Coucou (a sound of your own, and the built-in one when it fails), lunanoir21's dynamic island (it rings in spite of do not disturb). For the outputs: wayle (telling headphones by words when nothing better is known). For who listens and watches: Mandara (what must not count as a microphone, letting a burst of openings settle), Atoll (only a running stream that is linked to a source counts; a camera is known by its device), Capsule. For letters and emoji: mist (a line cut into runs, fonts mapped instead of read), yami (a font's number also names a style), DynamicRust (asking by letter), kumaUI (emoji fonts that swash leaves blank), mandara (a family for each script). For notifications: yami (answers only to the sender, sizes checked before memory is taken), drip (the pointer holds a message, and a moment longer), Capsule (a pointer that only rests there does not hold it for ever), qnotch (after a flood the rest is in the list; the end of quiet replays nothing), FluxIsland (saying what quiet held back). V-Notch (Apache-2.0; each moving bar has a loudest moment of its own, and is drawn again only when it moves by a whole pixel), shima (Apache-2.0; how far a late report may be behind). For network and Bluetooth: kumaUI (any signal is a reason to read everything once), yami (telling a missing password from a wrong one, removing a failed network), mandara (an open twin never wins), Tide Island (the agent only answers for the device being paired), Atoll (associated is not connected), k4 (trust before connecting), Isle (waiting for a service that is not there instead of asking again and again), kumaUI (a question must not start it). Mandara (a cookie the server accepts), mist (another output is not a change of volume), Tide Island (keep the balance, spare Bluetooth) and PixelPerch (the same message again only stays longer), isle (a battery held at a limit must not announce the charger again).
