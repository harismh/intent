"""One post-discovery public terminal-state regression.

The three corrupt store appends are synthetic inputs in a disposable authority,
not an assertion that the same history arose from a live process race.
"""

import copy
import json

from work_execution_support import PublicWorkFixture, WORK_REF, signed


class WorkExecutionLifecycle(PublicWorkFixture):
    def test_replay_rejects_revival_of_a_stopped_attempt(self):
        self.prepare_repository()
        self.create()
        self.launch()
        before = self.show()
        attempt = self.current(before)
        self.assertEqual(attempt["status"], "stopped")
        self.assertTrue(attempt["observation"]["quiescent"])
        original = json.loads(self.git("show", WORK_REF + ":work-execution.json"))
        revision = self.revision()
        self.observation = {"before": before, "subcases": []}
        for status, outcome in (("starting", "pending"), ("running", "running"), ("uncertain", "unknown")):
            with self.subTest(next_state=status):
                changed = copy.deepcopy(original)
                revived = copy.deepcopy(attempt)
                revived["status"] = status
                revived["observation"].update(outcome=outcome, quiescent=False)
                record = signed({"schema": "intent-work-record/1", "id": "terminal-revival-" + status,
                    "work_id": before["definition"]["id"], "kind": "observation",
                    "previous": original["records"][-1]["fingerprint"],
                    "payload": {"fence": before["fence"], "attempt": revived}})
                changed["records"].append(record)
                self.assertEqual(changed["records"][:-1], original["records"])
                self.assertEqual(signed(record), record)
                self.assertEqual(self.publish_corrupt_store(changed), revision)
                corrupt_revision = self.revision()
                case = {"transition": "stopped -> " + status, "appended_record": record,
                        "exact_parent_prefix_retained": True, "parent": revision,
                        "corrupt_revision": corrupt_revision}
                self.observation["subcases"].append(case)
                published = self.preserved()
                try:
                    try:
                        self.reject(self.work_args("work-show"))
                    finally:
                        case["public_command"] = self.commands[-1]
                        case["authority_unchanged_by_read"] = self.preserved() == published
                finally:
                    self.git("update-ref", WORK_REF, revision, corrupt_revision)
        self.assertEqual(self.show(), before)
