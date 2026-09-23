"""Assertions for RoundAfterSum.SumThenRound; policy judgment is separate."""
import unittest
from assertion_support import amounts, assert_amount
from invoice import round_after_sum


class RoundAfterSumTests(unittest.TestCase):
    def test_two_half_cents_sum_exactly_first(self):
        assert_amount(self, round_after_sum(amounts("0.005", "0.005")), "0.01")
        assert_amount(self, round_after_sum(amounts("0.005")), "0.01")
        assert_amount(self, round_after_sum(amounts("0.002", "0.003")), "0.01")

    def test_below_half_cents_sum_exactly_first(self):
        assert_amount(self, round_after_sum(amounts("1.004", "2.004")), "3.01")

    def test_every_line_and_input_order(self):
        assert_amount(self, round_after_sum(amounts("1.20", "2.30")), "3.50")
        assert_amount(self, round_after_sum(amounts("2.30", "1.20")), "3.50")
        assert_amount(self, round_after_sum(amounts("1.20", "1.20", "2.30")), "4.70")

    def test_empty_lines(self):
        assert_amount(self, round_after_sum([]), "0.00")

    def test_largest_fixture_precision(self):
        assert_amount(self, round_after_sum(amounts(*(["999999.999"] * 100))), "99999999.90")
        assert_amount(self, round_after_sum(amounts("1000000")), "1000000.00")


if __name__ == "__main__":
    unittest.main(verbosity=2)
