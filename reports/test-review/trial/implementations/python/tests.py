"""Draft tests derived from Hold and ExpireHold."""
from copy import deepcopy
import json
import sys
import unittest
from app import Rejected, expire, create, available

check = unittest.TestCase()


def later_expiry():
    for identity in ("h1", "", " 雪 "):
        for deadline in (-10, 0, 100):
            for offset in (0, 1, 10):
                record = {"id": identity, "expires_at": deadline, "status": "open"}
                expected = {"id": identity, "expires_at": deadline, "status": "expired"}
                check.assertEqual(expire(record, deadline + offset), expected)


def before_deadline():
    for deadline in (-10, 0, 100):
        record = {"id": "h1", "expires_at": deadline, "status": "open"}
        original = deepcopy(record)
        with check.assertRaises(Rejected):
            expire(record, deadline - 1)
        check.assertEqual(record, original)


def terminal_rejected():
    for tick in (-1, 0, 1):
        record = {"id": "h1", "expires_at": 0, "status": "expired"}
        original = deepcopy(record)
        with check.assertRaises(Rejected):
            expire(record, tick)
        check.assertEqual(record, original)


def creation():
    for identity in ("h1", "", " 雪 "):
        for deadline in (-10, 0, 100):
            expected = {"id": identity, "expires_at": deadline, "status": "open"}
            check.assertEqual(create(None, identity, deadline), expected)
    for state in ("open", "expired"):
        record = {"id": "existing", "expires_at": 0, "status": state}
        original = deepcopy(record)
        with check.assertRaises(Rejected):
            create(record, "replacement", 123)
        check.assertEqual(record, original)


def expiry_rule():
    later_expiry()
    before_deadline()
    terminal_rejected()


def lifecycle():
    creation()
    expiry_rule()
    record = create(None, "journey", 0)
    record = expire(record, 1)
    original = deepcopy(record)
    with check.assertRaises(Rejected):
        expire(record, 2)
    check.assertEqual(record, original)


def boundary():
    for deadline in (-10, 0, 100):
        for offset in (-1, 0, 1):
            tick = deadline + offset
            check.assertEqual(available(None, tick), {"create"})
            record = {"id": "h1", "expires_at": deadline, "status": "open"}
            original = deepcopy(record)
            expected = {"expire"} if offset >= 0 else set()
            check.assertEqual(available(record, tick), expected)
            check.assertEqual(record, original)
            record["status"] = "expired"
            original = deepcopy(record)
            check.assertEqual(available(record, tick), set())
            check.assertEqual(record, original)


GROUPS = {"hold.entity": lifecycle, "hold.create": creation,
          "hold.expire": expiry_rule, "hold.surface": boundary}


def main():
    request = json.load(sys.stdin)
    results = []
    for case in request["checks"]:
        try:
            GROUPS[case["id"]]()
            outcome, details = "passed", "Native assertions passed"
        except Exception as exc:
            outcome, details = "failed", type(exc).__name__ + ": " + str(exc)
        results.append({"check_id": case["id"], "outcome": outcome, "details": details})
    print(json.dumps({"schema": "intent-test-results/1", "request_id": request["request_id"], "results": results}))
    return int(any(row["outcome"] != "passed" for row in results))


if __name__ == "__main__":
    sys.exit(main())
