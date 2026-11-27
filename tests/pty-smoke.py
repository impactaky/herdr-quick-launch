"""Exercise the real popup/worker/CLI boundary, never the installed Herdr."""
import fcntl
import json
import os
from pathlib import Path
import pty
import select
import signal
import struct
import subprocess
import sys
import tempfile
import termios
import time

FAKE = r'''#!/usr/bin/env python3
import json, os, subprocess, sys, time
args=sys.argv[1:]
block = os.environ.get('FAKE_BLOCK') == ' '.join(args[:2])
child = subprocess.Popen(['sleep', '30']) if block else None
assert 'CODEX_THREAD_ID' not in os.environ
with open(os.environ['FAKE_LOG'],'a') as f:
    f.write(json.dumps({'args':args,'sid':os.getsid(0),'pid':os.getpid(),'child':child.pid if child else None})+'\n')
if block:
    child.wait()
if args[:2]==['workspace','list']:
    result={'workspaces':[{'workspace_id':'w7','label':'Existing'}]}
elif args[1]=='create':
    result={'root_pane':{'pane_id':'w2:p1'}}
elif args[:2]==['pane','process-info']:
    result={'process_info':{'shell_pid':42,'foreground_processes':[{'pid':42}]}}
elif args[:2]==['agent','prompt'] and os.environ['FAKE_FAIL_PROMPT']=='1':
    print(f'Herdr rejected argv: {args!r}', file=sys.stderr)
    sys.exit(1)
else:
    if args[:2]==['agent','wait'] and 'FAKE_RELEASE' in os.environ:
        deadline=time.monotonic()+5
        while not os.path.exists(os.environ['FAKE_RELEASE']):
            if time.monotonic() >= deadline:
                sys.exit('test did not release agent wait')
            time.sleep(.01)
    result={}
print(json.dumps({'result':result}))
'''


def wait_until(predicate, timeout=5):
    deadline=time.monotonic()+timeout
    while time.monotonic()<deadline:
        value=predicate()
        if value:
            return value
        time.sleep(.01)
    raise AssertionError('Timed out')


def case(binary, directory, input_bytes, launched, restore=False, failed=False,
         plugin=False, block=None):
    log=directory/'calls.jsonl'
    log.write_text('')
    fake=directory/'herdr'
    fake.write_text(FAKE)
    fake.chmod(0o700)
    config=directory/'config.toml'
    config.write_text("[theme]\nname='one-dark'\n")
    env=dict(os.environ,HERDR_BIN_PATH=str(fake),HERDR_CONFIG_PATH=str(config),
             XDG_CONFIG_HOME=str(directory),XDG_STATE_HOME=str(directory/'state'),
             FAKE_LOG=str(log),FAKE_FAIL_PROMPT=str(int(failed)),CODEX_THREAD_ID='stale-test-thread',TERM='xterm-256color',NO_COLOR='1')
    env.update(HERDR_PLUGIN_CONFIG_DIR=str(directory/'plugin config'),
               HERDR_PLUGIN_STATE_DIR=str(directory/'plugin state'))
    release=directory/'release-agent'
    if block:
        env['FAKE_BLOCK']=block
    elif launched:
        env['FAKE_RELEASE']=str(release)
    saved_path=directory/'state/herdr-quick-launch/preferences.json'
    plugin_path=directory/'plugin state/preferences.json'

    def calls():
        return [json.loads(line) for line in log.read_text().splitlines()]

    def alive(pid):
        try:
            return Path(f'/proc/{pid}/stat').read_text().rsplit(')',1)[1].split()[0] != 'Z'
        except FileNotFoundError:
            return False
    saved={'kind':'codex','model':'gpt-6.1-sol','effort':'xhigh'}
    if restore:
        saved_path.parent.mkdir(parents=True)
        saved_path.write_text(json.dumps(saved))
    master,slave=pty.openpty()
    fcntl.ioctl(slave,termios.TIOCSWINSZ,struct.pack('HHHH',17,76,0,0))
    command=[binary,'--cwd',str(directory)]
    if plugin:
        command.append('--plugin-pane')
    child=subprocess.Popen(command,stdin=slave,stdout=slave,stderr=slave,env=env)
    popup_sid=os.getsid(child.pid)
    os.close(slave)
    output=b''
    def rendered(fragment):
        nonlocal output
        if select.select([master],[],[],.05)[0]:
            output+=os.read(master,65536)
        return fragment in output
    try:
        wait_until(lambda: rendered(b'Quick Launch'))
        assert b'48;2;40;44;52m' in output, output
        if restore:
            wait_until(lambda: rendered(b'xhigh'))
            assert b'gpt-6.1-sol' in output and b'codex' in output, output
        if block == 'workspace list':
            blocked=wait_until(lambda: next((c for c in calls() if c['child']), None))
        os.write(master,input_bytes)
        if plugin and launched:
            wait_until(lambda: rendered('Launching…'.encode()))
            wait_until(lambda: any(c['args'][:2]==['agent','wait'] for c in calls()))
            assert child.poll() is None,output
            if not block:
                release.touch()
        if block == 'agent wait':
            blocked=wait_until(lambda: next((c for c in calls() if c['child']), None))
            child.send_signal(signal.SIGHUP)
        child.wait(timeout=5)
        assert child.returncode==int(plugin and failed),output
        if block:
            wait_until(lambda: not alive(blocked['pid']) and not alive(blocked['child']))
            assert not any(c['args'][:2] in (['agent','prompt'], ['notification','show']) for c in calls())
            return
    finally:
        if child.poll() is None:
            child.kill()
        child.wait()
        os.close(master)
    if launched and not plugin:
        assert not any(c['args'][:2]==['agent','prompt'] for c in calls())
        release.touch()  # The detached worker can continue after the popup and PTY exit.
    if launched:
        final=['notification','show'] if failed or plugin else ['agent','prompt']
        wait_until(lambda:any(c['args'][:2]==final for c in calls()))
        mutations=[c for c in calls() if c['args'][:2]!=['workspace','list']]
        expected=[['workspace','create'],['pane','process-info'],['agent','start'],['agent','wait'],['agent','prompt']]
        if failed or plugin:
            expected.append(['notification','show'])
        assert [c['args'][:2] for c in mutations]==expected,mutations
        create=mutations[0]['args']
        assert create[create.index('--label')+1]=='Quick Launch',create
        assert mutations[4]['args'][-1]=='README の誤字を探して\n日本語 ABC $HOME `literal`'
        if failed:
            assert mutations[5]['args']==['notification','show','Quick Launch failed','--body','Could not send prompt']
        if plugin and not failed:
            assert mutations[5]['args']==['notification','show','Quick Launch complete']
        assert all((c['sid']==popup_sid)==plugin for c in mutations),mutations
        written_path=plugin_path if plugin else saved_path
        expected_selection=saved if restore else {'kind':'claude','model':'opus','effort':'medium'}
        assert json.loads(written_path.read_text())==expected_selection
        assert written_path.stat().st_mode & 0o777 == 0o600
        assert list(written_path.parent.iterdir())==[written_path]
        if plugin and restore:
            assert json.loads(saved_path.read_text())==saved
        if not plugin:
            assert not plugin_path.exists()
    else:
        assert all(c['args'][:2]==['workspace','list'] for c in calls()),calls()
        if restore:
            assert json.loads(saved_path.read_text())==saved
        else:
            assert not saved_path.exists()


with tempfile.TemporaryDirectory(prefix='ql-test-') as temporary:
    root=Path(temporary)
    launch_keys=b'\x1b[200~'+ 'README の誤字を探して\n日本語 ABC $HOME `literal`'.encode()+b'\x1b[201~\r'
    for name,keys,launched,restore,failed in [
        ('launch',launch_keys,True,False,False),
        ('prompt-failure',launch_keys,True,False,True),
        ('cancel',b'\x1b',False,False,False),
        ('blank',b'  \r\x1b',False,False,False),
        ('restore',b'\x1b',False,True,False),
    ]:
        directory=root/name
        directory.mkdir()
        case(sys.argv[1],directory,keys,launched,restore,failed)
    for name,keys,launched,restore,failed,block in [
        ('plugin-launch',launch_keys+b'\r\r',True,True,False,None),
        ('plugin-failure',launch_keys+b'\r',True,False,True,None),
        ('plugin-cancel-discovery',b'\x1b',False,False,False,'workspace list'),
        ('plugin-close-during-launch',launch_keys,True,False,False,'agent wait'),
    ]:
        directory=root/name
        directory.mkdir()
        case(sys.argv[1],directory,keys,launched,restore,failed,plugin=True,block=block)
print('PTY standalone and plugin launch, duplicate input, sanitized failure, literal prompt, preferences and early termination: PASS')
