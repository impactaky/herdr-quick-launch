"""Check plugin configuration and action lookup without a running Herdr."""
import fcntl
import json
import os
from pathlib import Path
import pty
import struct
import subprocess
import sys
import tempfile
import termios

BINARY = sys.argv[1]


def config(directory):
    legacy_config = directory / 'xdg config/herdr-quick-launch/models.toml'
    legacy_state = directory / 'xdg state/herdr-quick-launch/preferences.json'
    plugin_config = directory / 'plugin config/models.toml'
    plugin_state = directory / 'plugin state/preferences.json'
    explicit = directory / 'explicit.toml'
    for path in [legacy_config, legacy_state, plugin_config, plugin_state]:
        path.parent.mkdir(parents=True, exist_ok=True)
    env = dict(os.environ, XDG_CONFIG_HOME=str(legacy_config.parent.parent),
               XDG_STATE_HOME=str(legacy_state.parent.parent),
               HERDR_CONFIG_PATH=str(directory / 'unused.toml'),
               HERDR_PLUGIN_ID='another-plugin',
               HERDR_PLUGIN_CONFIG_DIR=str(plugin_config.parent),
               HERDR_PLUGIN_STATE_DIR=str(plugin_state.parent), TERM='xterm-256color')

    def render(*args, error=False):
        master, slave = pty.openpty()
        fcntl.ioctl(slave, termios.TIOCSWINSZ, struct.pack('HHHH', 18, 95, 0, 0))
        try:
            result = subprocess.run(
                [BINARY, '--cwd', str(directory), '--measure-startup', *args],
                stdin=slave, stdout=slave, stderr=subprocess.PIPE, env=env, timeout=4)
            if error:
                assert result.returncode == 1, result
                return result.stderr
            assert result.returncode == 0, result.stderr
            return os.read(master, 65536)
        finally:
            os.close(slave)
            os.close(master)

    plugin = '--plugin-pane'
    assert b'opus' in render(plugin)
    legacy_config.write_text('claude=["legacy-choice"]\ncodex=["legacy-codex"]\n')
    assert b'legacy-choice' in render(plugin)
    legacy_state.write_text(json.dumps(dict(kind='codex', model='legacy-codex', effort='xhigh')))
    assert b'legacy-codex' in render(plugin)
    plugin_config.write_text('claude=["plugin-choice"]\ncodex=["plugin-codex"]\n')
    assert b'plugin-choice' in render(plugin)
    plugin_state.write_text(json.dumps(dict(kind='codex', model='plugin-codex', effort='low')))
    assert b'plugin-codex' in render(plugin)
    assert b'legacy-codex' in render()

    plugin_config.write_text('broken TOML')
    assert b'models.toml' in render(plugin, error=True)
    explicit.write_text('claude=["explicit-choice"]\ncodex=["explicit-codex"]\n')
    assert b'explicit-choice' in render(plugin, '--models', str(explicit))
    explicit.unlink()
    assert b'explicit.toml' in render(plugin, '--models', str(explicit), error=True)
    plugin_config.unlink()
    plugin_config.symlink_to(directory / 'missing')
    assert b'models.toml' in render(plugin, error=True)
    plugin_config.unlink()
    plugin_state.write_text('broken JSON')
    assert b'preferences.json' in render(plugin, error=True)
    assert b'legacy-codex' in render()
    env.pop('HERDR_PLUGIN_CONFIG_DIR')
    env.pop('HERDR_PLUGIN_STATE_DIR')
    assert b'legacy-codex' in render(plugin)


def action(directory):
    cwd = directory / 'live cwd $HOME; `literal`'
    cwd.mkdir()
    fake = directory / 'custom herdr'
    log = directory / 'calls.jsonl'
    fake.write_text("""#!/usr/bin/env python3
import json, os, sys
args = sys.argv[1:]
with open(os.environ['FAKE_LOG'], 'a') as f:
    f.write(json.dumps(args) + '\\n')
print(json.dumps({'result': {'pane': {'cwd': '/stale',
    'foreground_cwd': os.environ['FAKE_CWD']}}}))
""")
    fake.chmod(0o700)
    env = dict(os.environ, HERDR_BIN_PATH=str(fake), HERDR_PANE_ID='w7:p3',
               HERDR_PLUGIN_CONTEXT_JSON='{"focused_pane_id":"w7:p3","focused_pane_cwd":"/stale"}',
               FAKE_CWD=str(cwd), FAKE_LOG=str(log))
    subprocess.run([BINARY, '--plugin-open'], cwd=directory, env=env, check=True, timeout=4)
    assert [json.loads(line) for line in log.read_text().splitlines()] == [
        ['pane', 'get', 'w7:p3'],
        ['plugin', 'pane', 'open', '--plugin', 'herdr-quick-launch',
         '--entrypoint', 'popup', '--cwd', str(cwd)],
    ]
    log.unlink()
    env.pop('HERDR_PANE_ID')
    result = subprocess.run([BINARY, '--plugin-open'], env=env, capture_output=True, timeout=4)
    assert result.returncode == 1 and b'Missing invoking pane ID' in result.stderr
    assert not log.exists()


with tempfile.TemporaryDirectory(prefix='ql-context-') as temporary:
    config(Path(temporary))
    action(Path(temporary))
print('Plugin config precedence, broken overrides, standalone isolation and action argv: PASS')
