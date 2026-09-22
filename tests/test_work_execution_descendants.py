"""One public regression for conservative escaped-descendant quiescence."""
import json
import os
import shutil
import signal
import subprocess
import uuid

from work_execution_support import ROOT, PublicWorkFixture


class WorkExecutionDescendants(PublicWorkFixture):
    def cleanup_children(self):
        # Override the older fixture cleanup: this case never signals a PID
        # read from a file. Release the gated child and use owned Popen handles.
        release = getattr(self, 'release_file', None)
        if release is not None:
            release.touch(exist_ok=True)
        for child in getattr(self, 'children', []):
            if child.poll() is None:
                child.send_signal(signal.SIGTERM)
            try:
                child.communicate(timeout=12)
            except subprocess.TimeoutExpired:
                child.kill()  # This is still the live Popen-owned supervisor.
                child.communicate(timeout=5)
        if getattr(self, 'escaped_identity', None):
            self.wait_for(lambda: not self.child_alive(), 'released fixture descendant to cease')
            if hasattr(self, 'observation'):
                self.observation['cleanup'] = {'release_file_written': True,
                    'escaped_process_after': self.inspect_pid(self.escaped_identity['pid']),
                    'saved_pid_signals': 0}

    def inspect_pid(self, pid):
        result = subprocess.run(['ps', '-ww', '-p', str(pid), '-o', 'pid=,ppid=,pgid=,stat=,lstart=', '-o', 'args='],
                                capture_output=True, text=True, timeout=5)
        if result.returncode not in (0, 1) or result.stderr.strip():
            raise RuntimeError('OS process observation failed: ' + result.stderr)
        if result.returncode == 1 and not result.stdout.strip() and not result.stderr.strip():
            return None
        rows = result.stdout.splitlines()
        if len(rows) != 1:
            raise RuntimeError('Ambiguous OS process rows: ' + result.stdout)
        fields = rows[0].split(None, 9)
        if len(fields) != 10 or int(fields[0]) != pid:
            raise RuntimeError('Ambiguous OS process identity: ' + result.stdout)
        row = {'pid': pid, 'ppid': int(fields[1]), 'pgid': int(fields[2]), 'stat': fields[3],
               'started': ' '.join(fields[4:9]), 'argv_text': fields[9], 'raw': result.stdout}
        try:
            row['sid'] = os.getsid(pid)
        except ProcessLookupError:
            return None
        return row

    def child_alive(self):
        row = self.inspect_pid(self.escaped_identity['pid'])
        if row is None or row['stat'].startswith('Z'):
            return False
        if self.escaped_identity['token'] not in row['argv_text']:
            raise RuntimeError('Ambiguous reused process identity')
        if hasattr(self, 'escaped_started') and row['started'] != self.escaped_started:
            raise RuntimeError('Observed child birth changed')
        return row

    def test_escaped_descendant_blocks_quiescence_until_observed_cessation(self):
        self.prepare_repository()
        self.create()
        shutil.copyfile(ROOT / 'tests/work_execution_descendant_fixture.py', self.host)
        self.release_file = self.path / 'release-escaped-tool'
        token = uuid.uuid4().hex
        self.configure_host(mode='escaped', release=str(self.release_file), token=token)
        invocation = self.background(*self.launch_args())
        self.wait_for(lambda: (self.path / 'first-ready.json').is_file(), 'host and separate-session child ready')
        self.escaped_identity = json.loads((self.path / 'escaped-tool.ready.json').read_text())
        self.assertEqual(self.escaped_identity['token'], token)
        before = self.await_host_observation()
        host = self.inspect_pid(self.captured()['pid'])
        child_before = self.child_alive()
        self.assertTrue(child_before)
        self.escaped_started = child_before['started']
        self.assertEqual(child_before['ppid'], host['pid'])
        self.assertEqual(child_before['pgid'], child_before['pid'])
        self.assertEqual(child_before['sid'], child_before['pid'])
        self.assertNotEqual(child_before['pgid'], host['pgid'])
        self.observation = {'fixture': 'deterministic POSIX separate-session descendant; not an actual model',
            'identity_limit': 'ps lstart has second resolution; this case additionally requires its unique invocation UUID in every live child observation',
            'before': before, 'host_before': host, 'child_before': child_before,
            'child_ready': self.escaped_identity, 'signals': []}
        self.assertIsNone(invocation[0].poll())
        invocation[0].send_signal(signal.SIGTERM)
        self.observation['signals'].append({'signal': 'SIGTERM', 'target': 'live Popen-owned supervisor',
                                            'pid_observation': invocation[0].pid})
        self.finish(invocation, (1,))
        after = self.show()
        child_after = self.child_alive()
        self.observation.update(after=after, child_after=child_after)
        self.assertTrue(child_after, 'Escaped child must still be live for this counterexample')
        self.assertEqual(child_after['started'], child_before['started'])
        current = self.current(after)
        self.assertEqual(current['status'], 'uncertain')
        self.assertFalse(current['observation']['quiescent'])
        self.assertEqual(current['observation']['session_id'], 'fixture-session-0001')
        self.assertNotEqual(current['observation']['outcome'], 'succeeded')
        self.reject(self.launch_args(attempt='competing'))
        self.reject(self.launch_args(attempt='premature-resume', previous='first'))
        recovered_live = self.cli(*self.work_args('work-recover'))
        self.observation['recovered_while_child_live'] = recovered_live
        self.assertTrue(self.child_alive())
        self.assertEqual(self.current(recovered_live)['status'], 'uncertain')
        self.assertFalse(self.current(recovered_live)['observation']['quiescent'])
        self.release_file.touch()
        self.wait_for(lambda: not self.child_alive(), 'natural escaped-child cessation')
        self.observation['child_after_release'] = self.inspect_pid(self.escaped_identity['pid'])
        self.observation['natural_exit'] = json.loads((self.path / 'escaped-tool.done.json').read_text())
        self.assertEqual(self.observation['natural_exit']['reason'], 'release-file')
        recovered = self.cli(*self.work_args('work-recover'))
        self.observation['recovered_after_cessation'] = recovered
        self.assertEqual(recovered['status'], 'pending')
        self.assertEqual(recovered['fence'], before['fence'])
        self.assertEqual(recovered['current_attempt'], 'first')
        self.assertEqual(self.current(recovered)['status'], 'stopped')
        self.assertTrue(self.current(recovered)['observation']['quiescent'])
        self.assertEqual(self.current(recovered)['observation']['session_id'], 'fixture-session-0001')
        self.assertNotEqual(self.current(recovered)['observation']['outcome'], 'succeeded')
        self.configure_host(mode='success', label='second')
        self.launch(attempt='second', previous='first')
        continued = self.show()
        self.observation['explicit_continuation'] = continued
        self.assertEqual(continued['fence'], before['fence'] + 1)
        self.assertEqual(self.current(continued)['parent_attempt'], 'first')
        self.assertEqual(self.current(continued)['workspace'], self.current(before)['workspace'])
        self.assertEqual(self.current(continued)['observation']['session_id'], 'fixture-session-0001')
        self.assertEqual(self.current(continued)['observation']['outcome'], 'succeeded')
        self.assertIsNone(continued['completion'])
