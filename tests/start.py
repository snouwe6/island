"""The start script tidies up however the island ends, also when its terminal is closed.

    python3 tests/start.py

Nothing real is touched: the island, umbriel and systemctl are stand-ins that only write down what they
are asked.
"""
import os
import pathlib
import pty
import shutil
import signal
import sys
import tempfile
import time

HERE = pathlib.Path(__file__).resolve().parent.parent
failed = False


def ends(how, end):
    """Run the script in a terminal of its own, end it, and see whether the gestures came back."""
    global failed
    with tempfile.TemporaryDirectory() as box:
        box = pathlib.Path(box)
        log = box / "log"
        log.touch()
        stand_ins = {
            "systemctl": 'case $* in *start*) echo tidying >>"$LOG"; sleep .3 ;; esac\n'
            'echo "systemctl $*" >>"$LOG"',
            "umbriel": 'echo "umbriel $*" >>"$LOG"',
            # Runs until a signal ends it, like the real one, and says no when asked for its state.
            "target/release/island": '[ -n "$1" ] && exit 1\n'
            'trap "exit 0" INT TERM HUP\necho ready >>"$LOG"\nwhile :; do sleep .05; done',
        }
        for name, text in stand_ins.items():
            file = box / name
            file.parent.mkdir(parents=True, exist_ok=True)
            file.write_text("#!/usr/bin/env bash\n" + text + "\n")
            file.chmod(0o755)
        shutil.copy(HERE / "start", box / "start")
        child, terminal = pty.fork()
        if child == 0:
            os.environ.update(LOG=str(log), PATH=f"{box}:{os.environ['PATH']}")
            os.execv(box / "start", ["start"])
        wait(lambda: "ready" in log.read_text())
        end(child, terminal, lambda: wait(lambda: "tidying" in log.read_text()))
        good = wait(lambda: "--user start libinput-gestures" in log.read_text())
        good = good and "umbriel config unset" in log.read_text()
        print("ok  " if good else "FAIL", how, "" if good else log.read_text())
        failed |= not good
        try:
            os.killpg(child, signal.SIGKILL)  # only what this test started
        except ProcessLookupError:
            pass
        os.waitpid(child, 0)


def wait(done):
    until = time.time() + 5
    while time.time() < until:
        if done():
            return True
        time.sleep(0.05)
    return False


ends("Ctrl+C", lambda child, terminal, tidying: os.write(terminal, b"\x03"))
ends("its terminal is closed", lambda child, terminal, tidying: os.close(terminal))
ends("told to stop", lambda child, terminal, tidying: os.killpg(child, signal.SIGTERM))


def close_window(child, terminal, tidying):
    """systemd ends what is left of a window's programs, also a script that is still tidying up."""
    os.close(terminal)
    tidying()
    os.killpg(child, signal.SIGTERM)


ends("its window is closed, and systemd cleans up", close_window)
print("ALL OK" if not failed else "FAILED")
sys.exit(failed)
