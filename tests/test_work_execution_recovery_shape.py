"""One synthetic historical-projection regression for malformed host identity.

The real deterministic child finishes first. Only the disposable Git authority
is projected to a genuine earlier nonterminal record, then receives a valid
observation append with a scalar/array inside the opaque process identity string.
This is a deliberate retained-input stimulus, not a claim about live history.
"""
import copy
import json
import signal
import subprocess

from work_execution_support import PublicWorkFixture, WORK_REF, sha, signed


class WorkExecutionRecoveryShape(PublicWorkFixture):
    def cleanup_children(self):
        gate = getattr(self, 'recovery_gate', None)
        if gate is not None:
            gate.touch(exist_ok=True)
        stopped = []
        for child in getattr(self, 'children', []):
            if child.poll() is None:
                child.send_signal(signal.SIGTERM)
                stopped.append({'owned_supervisor_pid': child.pid, 'signal': 'SIGTERM'})
            try:
                child.communicate(timeout=12)
            except subprocess.TimeoutExpired:
                child.kill()
                stopped.append({'owned_supervisor_pid': child.pid, 'signal': 'SIGKILL'})
                child.communicate(timeout=5)
        if hasattr(self, 'observation'):
            self.observation['cleanup'] = {'owned_supervisor_stops': stopped, 'saved_pid_signals': 0}

    def observed_files(self):
        paths = [*self.path.glob('*-captured.json'), *self.path.glob('*-version.json'),
                 *self.path.glob('*-ready.json'), *self.path.glob('*-signals.json'),
                 *self.path.glob('*-exec-start-*.json')]
        paths += [path for path in self.artifacts().rglob('*') if path.is_file()]
        return {str(path): sha(path) for path in paths}

    def test_recover_retains_uncertainty_for_nonobject_process_identity(self):
        self.prepare_repository()
        self.create()
        gate = self.path / 'finish-original-host'
        self.recovery_gate = gate
        self.configure_host(gate=str(gate))
        invocation = self.background(*self.launch_args())
        try:
            self.wait_for(lambda: (self.path / 'first-ready.json').exists(), 'real fixture session')
            historical = self.await_host_observation()
            historical_revision = historical['revision']
            original = json.loads(self.git('show', historical_revision + ':work-execution.json'))
        finally:
            gate.touch()
            self.finish(invocation)
        final = self.show()
        self.assertEqual(self.current(final)['status'], 'stopped')
        self.assertTrue(self.current(final)['observation']['quiescent'])
        self.assertEqual(self.current(final)['observation']['outcome'], 'succeeded')
        final_revision = final['revision']
        self.observation = {'real_final_state': final, 'historical_state': historical,
            'stimulus': 'Synthetic historical projection after actual fixture exit; no live race claim', 'subcases': []}
        for label, malformed in (('scalar', 'true'), ('array', '[]')):
            with self.subTest(identity_shape=label):
                self.git('update-ref', WORK_REF, historical_revision, final_revision)
                case = {'shape': label, 'opaque_identity': malformed, 'projected_revision': historical_revision,
                        'original_final_revision': final_revision}
                self.observation['subcases'].append(case)
                try:
                    projected = self.show()
                    self.assertEqual(projected, historical)
                    attempt = copy.deepcopy(self.current(projected))
                    attempt['observation']['process_identity'] = malformed
                    record = signed({'schema': 'intent-work-record/1', 'id': 'malformed-identity-' + label,
                        'work_id': projected['definition']['id'], 'kind': 'observation',
                        'previous': original['records'][-1]['fingerprint'],
                        'payload': {'fence': projected['fence'], 'attempt': attempt}})
                    changed = copy.deepcopy(original)
                    changed['records'].append(record)
                    self.assertEqual(changed['records'][:-1], original['records'])
                    self.assertEqual(signed(record), record)
                    self.assertEqual(self.publish_corrupt_store(changed), historical_revision)
                    case.update(appended_record=record, exact_parent_prefix_retained=True)
                    admitted = self.show()
                    case['admitted_public_state'] = admitted
                    self.assertEqual(self.current(admitted)['observation']['process_identity'], malformed)
                    preserved = self.preserved()
                    before_files = self.observed_files()
                    result = self.raw(*self.work_args('work-recover', expected=admitted['revision'], fence=admitted['fence']))
                    case['public_command'] = self.commands[-1]
                    after_preserved = self.preserved()
                    case['non_work_authority_unchanged'] = {k: v for k, v in preserved.items() if k != 'work'} == {k: v for k, v in after_preserved.items() if k != 'work'}
                    after_files = self.observed_files()
                    case['existing_evidence_unchanged'] = all(after_files.get(path) == value for path, value in before_files.items())
                    case['new_fixture_effects'] = [path for path in after_files.keys() - before_files.keys()
                        if not path.startswith(str(self.artifacts()) + '/')]
                    self.assertTrue(case['non_work_authority_unchanged'])
                    self.assertTrue(case['existing_evidence_unchanged'])
                    self.assertEqual(case['new_fixture_effects'], [])
                    self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
                    recovered = json.loads(result.stdout)
                    case['recovered'] = recovered
                    self.assertEqual(recovered['schema'], 'intent-work-status/1')
                    self.assertEqual(recovered['definition'], admitted['definition'])
                    self.assertEqual(recovered['fence'], admitted['fence'])
                    self.assertEqual(recovered['current_attempt'], admitted['current_attempt'])
                    self.assertEqual(len(recovered['attempts']), len(admitted['attempts']))
                    current = self.current(recovered)
                    for key in ('id', 'work_id', 'fence', 'parent_attempt', 'workspace'):
                        self.assertEqual(current[key], attempt[key])
                    self.assertEqual(current['status'], 'uncertain')
                    self.assertFalse(current['observation']['quiescent'])
                    self.assertNotEqual(current['observation']['outcome'], 'succeeded')
                    self.assertEqual(current['observation']['session_id'], attempt['observation']['session_id'])
                    self.assertTrue(current['observation']['diagnostic'] or recovered['diagnostics'])
                    self.assertIsNone(recovered['completion'])
                    records_after = json.loads(self.git('show', WORK_REF + ':work-execution.json'))['records']
                    self.assertEqual(records_after[:len(changed['records'])], changed['records'])
                finally:
                    self.git('update-ref', WORK_REF, final_revision, self.revision())
        self.assertEqual(self.show(), final)
