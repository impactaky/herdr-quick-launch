#!/usr/bin/env python3
"""Measure exec through the actual first TUI frame flushed to a PTY (10 runs)."""
import argparse
import fcntl
import os
from pathlib import Path
import pty
import select
import statistics
import struct
import subprocess
import termios
import time


def measure(binary, cwd):
    master, slave = pty.openpty()
    fcntl.ioctl(slave, termios.TIOCSWINSZ, struct.pack("HHHH", 17, 76, 0, 0))
    env = dict(os.environ, TERM="xterm-256color", COLORTERM="truecolor")
    started = time.perf_counter_ns()
    child = subprocess.Popen([str(binary), "--cwd", str(cwd), "--measure-startup"],
                             stdin=slave, stdout=slave, stderr=slave, env=env)
    os.close(slave)
    data = b""
    try:
        while time.perf_counter_ns() - started < 5_000_000_000:
            if not select.select([master], [], [], 0.1)[0]:
                continue
            try:
                chunk = os.read(master, 65536)
            except OSError:
                break
            if not chunk:
                break
            data += chunk
            if b"\x1b]777;quick-launch-ready\x07" in data:
                elapsed = (time.perf_counter_ns() - started) / 1_000_000
                child.wait(timeout=5)
                if child.returncode:
                    raise RuntimeError(data.decode(errors="replace"))
                return elapsed
        raise RuntimeError("First-frame marker not received: " + data.decode(errors="replace"))
    finally:
        if child.poll() is None:
            child.kill()
        child.wait()
        os.close(master)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=lambda p: Path(p).resolve())
    parser.add_argument("--cwd", type=lambda p: Path(p).resolve(), default=Path.cwd())
    args = parser.parse_args()
    values = [measure(args.binary, args.cwd) for _ in range(10)]
    print("first_frame_ms: " + ", ".join(f"{v:.3f}" for v in values))
    median = statistics.median(values)
    print(f"median_ms: {median:.3f} (10 runs, exec to first frame on PTY)")
    raise SystemExit(0 if median <= 100 else 1)


if __name__ == "__main__":
    main()
