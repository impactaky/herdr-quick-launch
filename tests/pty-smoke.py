"""Exercise the real popup/worker/CLI boundary, never the installed Herdr."""
import fcntl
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
import time

FAKE = r'''#!/usr/bin/env python3
import json, os, sys, time
args=sys.argv[1:]
assert 'CODEX_THREAD_ID' not in os.environ
with open(os.environ['FAKE_LOG'],'a') as f:
    f.write(json.dumps({'args':args,'sid':os.getsid(0)})+'\n')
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
    if args[:2]==['agent','wait']:
        time.sleep(.3)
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


def case(binary, directory, input_bytes, launched, restore=False, failed=False):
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
    saved_path=directory/'state/herdr-quick-launch/preferences.json'
    saved={'kind':'codex','model':'gpt-6.1-sol','effort':'xhigh'}
    if restore:
        saved_path.parent.mkdir(parents=True)
        saved_path.write_text(json.dumps(saved))
    master,slave=pty.openpty()
    fcntl.ioctl(slave,termios.TIOCSWINSZ,struct.pack('HHHH',17,76,0,0))
    child=subprocess.Popen([binary,'--cwd',str(directory)],stdin=slave,stdout=slave,stderr=slave,env=env)
    popup_sid=os.getsid(child.pid)
    os.close(slave)
    output=b''
    def first_frame():
        nonlocal output
        if select.select([master],[],[],.05)[0]:
            output+=os.read(master,65536)
        return b'Quick Launch' in output
    try:
        wait_until(first_frame)
        assert b'48;2;40;44;52m' in output, output
        if restore:
            wait_until(lambda: first_frame() and b'xhigh' in output)
            assert b'gpt-6.1-sol' in output and b'codex' in output, output
        os.write(master,input_bytes)
        child.wait(timeout=5)
        assert child.returncode==0,output
    finally:
        if child.poll() is None:
            child.kill()
        child.wait()
        os.close(master)  # Close the popup's PTY before the worker finishes waiting.
    def calls():
        return [json.loads(line) for line in log.read_text().splitlines()]
    if launched:
        final=['notification','show'] if failed else ['agent','prompt']
        wait_until(lambda:any(c['args'][:2]==final for c in calls()))
        mutations=[c for c in calls() if c['args'][:2]!=['workspace','list']]
        expected=[['workspace','create'],['pane','process-info'],['agent','start'],['agent','wait'],['agent','prompt']]
        if failed:
            expected.append(['notification','show'])
        assert [c['args'][:2] for c in mutations]==expected,mutations
        create=mutations[0]['args']
        assert create[create.index('--label')+1]=='Quick Launch',create
        assert mutations[4]['args'][-1]=='README の誤字を探して\n日本語 ABC $HOME `literal`'
        if failed:
            assert mutations[5]['args']==['notification','show','Quick Launch failed','--body','Could not send prompt']
        assert all(c['sid']!=popup_sid for c in mutations),mutations
        saved=json.loads((directory/'state/herdr-quick-launch/preferences.json').read_text())
        assert saved=={'kind':'claude','model':'opus','effort':'medium'},saved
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
print('PTY launch, detached worker, literal prompt, sanitized notification, environment isolation, preferences, cancel and blank: PASS')
