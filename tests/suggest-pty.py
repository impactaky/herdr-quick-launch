"""Real popup suggestion wiring and persisted-state secrecy, using only fakes."""
import fcntl
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
import json
import os
from pathlib import Path
import pty
import select
import struct
import subprocess
import sys
import tempfile
import termios
import threading
import time

SECRET = 'FAKE-KEY-MUST-NOT-LEAK'
FAKE = r'''#!/usr/bin/env python3
import json, os, sys
args = sys.argv[1:]
with open(os.environ['FAKE_LOG'], 'a') as f:
    f.write(json.dumps(args) + '\n')
if args[:2] == ['workspace', 'list']:
    result = {'workspaces': [{'workspace_id': 'w7', 'label': 'Existing', 'worktree': {'repo_name': 'repo'}}]}
elif args[:2] == ['agent', 'list']:
    result = {'agents': [{'pane_id': 'w7:p1', 'tokens': {'public_title': '公開作業'}}]}
elif args[1] == 'create':
    result = {'root_pane': {'pane_id': 'w7:p2'}}
elif args[:2] == ['pane', 'process-info']:
    result = {'process_info': {'shell_pid': 1, 'foreground_processes': [{'pid': 1}]}}
else:
    result = {}
print(json.dumps({'result': result}))
'''


def case(binary, directory, mode):
    plugin = mode.startswith('plugin-')
    pending = mode.endswith('pending')
    requests = []
    received = threading.Event()
    release = threading.Event()

    class Handler(BaseHTTPRequestHandler):
        def log_message(self, *args):
            pass

        def do_POST(self):
            body = json.loads(self.rfile.read(int(self.headers['Content-Length'])))
            assert self.headers['Authorization'] == 'Bearer ' + SECRET
            requests.append(body)
            received.set()
            if pending:
                release.wait(3)
            result = {'answers': {'destination': {'choice': 'w7', 'confidence': .96}}}
            data = json.dumps(result).encode()
            self.send_response(200)
            self.send_header('Content-Length', str(len(data)))
            self.end_headers()
            try:
                self.wfile.write(data)
            except BrokenPipeError:
                pass

    server = ThreadingHTTPServer(('127.0.0.1', 0), Handler)
    thread = threading.Thread(target=server.serve_forever, daemon=True)
    thread.start()
    fake = directory / 'herdr'
    fake.write_text(FAKE)
    fake.chmod(0o700)
    key = directory / 'key.sh'
    key_calls = directory / 'key-calls'
    key_pids = directory / 'key-pids'
    if mode == 'plugin-cancel-key':
        key.write_text(f"sleep 30 &\nprintf '%s %s' \"$$\" \"$!\" > '{key_pids}'\nwait\n")
    else:
        key.write_text(f"printf x >> '{key_calls}'\nprintf '%s\\n' '{SECRET}'\n")
    models = directory / 'models.toml'
    models.write_text('claude=["opus"]\ncodex=["gpt"]\n[suggest]\n'
                      f'key_command=["sh", {json.dumps(str(key))}]\n'
                      f'endpoint="http://127.0.0.1:{server.server_port}/systemone"\n')
    log = directory / 'calls.jsonl'
    log.touch()
    config = directory / 'theme.toml'
    config.write_text('[theme]\nname="one-dark"\n')
    state = directory / 'state'
    env = dict(os.environ, HERDR_BIN_PATH=str(fake), HERDR_CONFIG_PATH=str(config),
               XDG_STATE_HOME=str(state), FAKE_LOG=str(log), TERM='xterm-256color')
    master, slave = pty.openpty()
    fcntl.ioctl(slave, termios.TIOCSWINSZ, struct.pack('HHHH', 18, 95, 0, 0))
    command = [binary, '--cwd', str(directory), '--models', str(models)]
    if plugin:
        command.append('--plugin-pane')
        env['HERDR_PLUGIN_STATE_DIR'] = str(state / 'herdr-quick-launch')
    child = subprocess.Popen(command,
                             stdin=slave, stdout=slave, stderr=slave, env=env)
    os.close(slave)
    output = bytearray()

    def drain_until(predicate):
        deadline = time.monotonic() + 5
        while time.monotonic() < deadline:
            if select.select([master], [], [], .02)[0]:
                try:
                    output.extend(os.read(master, 65536))
                except OSError:
                    time.sleep(.01)
            if predicate():
                return
        raise AssertionError('Popup condition timed out: ' + repr(bytes(output)))

    try:
        drain_until(lambda: b'[Suggest]' in output and log.stat().st_size > 0)
        # Observe a normal input redraw before requesting any suggestion.
        os.write(master, b'\x1b[200~prompt\x1b[201~')
        drain_until(lambda: b'prompt' in output)
        # Wait for the async workspace snapshot through a visible dropdown.
        os.write(master, b'\t\t\t\t\r')
        drain_until(lambda: b'Existing' in output)
        os.write(master, b'\r')  # Keep the current new-workspace selection.
        assert not key_calls.exists() and not requests
        os.write(master, b'\x07')  # Ctrl+G
        if mode == 'plugin-cancel-key':
            drain_until(lambda: key_pids.exists() and len(key_pids.read_text().split()) == 2)
            os.write(master, b'\x1b')
            child.wait(timeout=2)
            assert child.returncode == 0
            for pid in key_pids.read_text().split():
                stat = Path(f'/proc/{pid}/stat')
                try:
                    assert stat.read_text().rsplit(')', 1)[1].split()[0] == 'Z'
                except FileNotFoundError:
                    pass
            assert not requests
            assert all(json.loads(line)[:2] == ['workspace', 'list']
                       for line in log.read_text().splitlines())
            return
        assert received.wait(3)
        if mode == 'success':
            # ratatui may skip the unchanged space with a cursor movement.
            drain_until(lambda: b'auto' in output and b'96%' in output)
        os.write(master, b'\r')
        drain_until(lambda: child.poll() is not None)
        child.wait(timeout=3)
        assert child.returncode == 0
        release.set()
        deadline = time.monotonic() + 3
        while time.monotonic() < deadline:
            calls = [json.loads(line) for line in log.read_text().splitlines()]
            if any(c[:2] == ['agent', 'prompt'] for c in calls):
                break
            time.sleep(.01)
        else:
            raise AssertionError('Detached launch did not finish')
        creates = [c for c in calls if c[1] == 'create']
        assert len(creates) == 1
        assert creates[0][:2] == (['tab', 'create'] if mode == 'success' else ['workspace', 'create'])
        assert len(requests) == 1 and requests[0]['state'] == 'prompt'
        assert key_calls.read_text() == 'x'
        assert SECRET.encode() not in output
        for path in [log, *state.rglob('*')]:
            if path.is_file():
                assert SECRET not in path.read_text(), path
        preferences = json.loads((state / 'herdr-quick-launch/preferences.json').read_text())
        assert preferences == {'kind': 'claude', 'model': 'opus', 'effort': 'medium'}
    finally:
        release.set()
        if child.poll() is None:
            child.kill()
        child.wait()
        os.close(master)
        server.shutdown()
        server.server_close()
        thread.join()


with tempfile.TemporaryDirectory(prefix='ql-suggest-pty-') as temporary:
    for mode in ['success', 'pending', 'plugin-pending', 'plugin-cancel-key']:
        directory = Path(temporary) / mode
        directory.mkdir()
        case(sys.argv[1], directory, mode)
print('PTY suggestion, lazy key/HTTP, pending Enter, preferences and log secrecy: PASS')
