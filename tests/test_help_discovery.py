"""Durable regression for the tiny, separately reviewed help-discovery Allium.

Canonical source: reports/work-execution/dogfood-template/specs/command-discovery.allium.
The same four-token public observation is used by the committed dogfood target.
This additive case does not modify or replace the frozen189-case main profile.
"""

import os
from pathlib import Path
import re
import subprocess
import tempfile
import unittest


class HelpDiscovery(unittest.TestCase):
    def test_review_commands_are_discoverable(self):
        binary = Path(os.environ["INTENT_HELP_TEST_BINARY"]).resolve(strict=True)
        with tempfile.TemporaryDirectory(prefix="intent-help-regression-") as directory:
            result = subprocess.run([str(binary), "--help"], cwd=directory,
                                    capture_output=True, text=True, timeout=10)
        self.observation = {"argv": [str(binary), "--help"], "exit_code": result.returncode,
                            "stdout": result.stdout, "stderr": result.stderr}
        self.assertEqual(result.returncode, 0, result.stderr)
        tokens = set(re.findall(r"(?<![A-Za-z0-9_-])[A-Za-z0-9_]+(?:-[A-Za-z0-9_]+)+(?![A-Za-z0-9_-])",
                                result.stdout))
        self.assertEqual(sorted({"review-init", "review-record", "review-baseline", "review-check"} - tokens), [],
                         "The existing review commands must be discoverable through successful --help")
