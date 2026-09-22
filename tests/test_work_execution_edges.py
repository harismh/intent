"""Two post-discovery regressions for existing frozen work-execution clauses.

The controlled child is the reviewed deterministic subprocess fixture, not a
model. Synthetic local governance exercises gates and is not a real approval.
"""

from work_execution_support import PublicWorkFixture, sha, write_json


class WorkExecutionEdges(PublicWorkFixture):
    def test_hold_retains_current_attempt_cancellation_request(self):
        self.prepare_repository()
        self.create()
        gate = self.path / "hold-fixture-go"
        self.configure_host(gate=str(gate), authority_repo=str(self.repo))
        invocation = self.background(*self.launch_args())
        self.wait_for(lambda: (self.path / "first-ready.json").exists(), "fixture ready")
        before = self.await_host_observation()
        self.observation = {"before": before}
        self.assertFalse(self.current(before)["cancellation_requested"])
        hold_path = self.path / "hold.json"
        write_json(hold_path, {"schema": "intent-work-hold/1", "id": "observe-hold-intent",
            "reason": "Synthetic fixture hold for the canonical cancellation-intent postcondition",
            "supplier": {"kind": "agent", "id": "synthetic-edge-controller"}, "decision_references": []})
        self.live_control("work-hold", "work", "--hold", hold_path)
        self.finish(invocation, (1,))
        after = self.show()
        self.observation["after"] = after
        current = self.current(after)
        self.assertEqual(after["status"], "held")
        self.assertEqual(current["status"], "stopped")
        self.assertTrue(current["observation"]["quiescent"])
        self.assertTrue(current["cancellation_requested"],
                        "HoldDependentExecution must durably retain the current attempt's cancellation request")

    def test_pending_stopped_attempt_without_session_allows_fresh_launch(self):
        self.prepare_repository()
        self.create()
        self.configure_host(mode="missing_session")
        self.launch(code=1)
        before = self.show()
        first = self.current(before)
        self.observation = {"before": before}
        self.assertEqual(before["status"], "pending")
        self.assertEqual(first["status"], "stopped")
        self.assertTrue(first["observation"]["quiescent"])
        self.assertIsNone(first["observation"]["session_id"])
        retained = {str(path): sha(path) for path in self.artifacts().iterdir() if path.is_file()}
        self.configure_host(label="fresh")
        result = self.raw(*self.launch_args(attempt="fresh"))
        self.observation["fresh_launch"] = {"exit_code": result.returncode, "stdout": result.stdout, "stderr": result.stderr}
        self.assertEqual(result.returncode, 0, result.stderr + result.stdout)
        after = self.show()
        self.observation["after"] = after
        current = self.current(after)
        self.assertEqual(after["status"], "pending")
        self.assertEqual(after["fence"], before["fence"] + 1)
        self.assertEqual(current["id"], "fresh")
        self.assertIsNone(current["parent_attempt"])
        self.assertNotEqual(current["workspace"], first["workspace"])
        self.assertEqual(self.git("rev-parse", "HEAD", root=current["workspace"]), before["definition"]["base_revision"])
        self.assertEqual(current["status"], "stopped")
        self.assertTrue(current["observation"]["quiescent"])
        self.assertEqual(current["observation"]["outcome"], "succeeded")
        self.assertEqual(after["attempts"][0], first)
        self.assertEqual({name: sha(self.artifacts() / name.rsplit("/", 1)[-1]) for name in retained}, retained)
        self.assertIsNone(after["completion"])
