"""Assertions for RoundEachLine.RoundThenSum; policy judgment is separate."""
import unittest
from assertion_support import amounts, assert_amount
from invoice import round_each_line


class RoundEachLineTests(unittest.TestCase):
    def test_two_half_cents_round_individually(self):
        assert_amount(self, round_each_line(amounts("0.005", "0.005")), "0.02")

    def test_below_half_cents_round_individually(self):
        assert_amount(self, round_each_line(amounts("1.004", "2.004")), "3.00")

    def test_every_line_and_input_order(self):
        assert_amount(self, round_each_line(amounts("1.20", "2.30")), "3.50")
        assert_amount(self, round_each_line(amounts("2.30", "1.20")), "3.50")
        assert_amount(self, round_each_line(amounts("1.20", "1.20", "2.30")), "4.70")

    def test_empty_lines(self):
        assert_amount(self, round_each_line([]), "0.00")

    def test_largest_fixture_precision(self):
        assert_amount(self, round_each_line(amounts(*(["999999.999"] * 100))), "100000000.00")
        assert_amount(self, round_each_line(amounts("1000000")), "1000000.00")


if __name__ == "__main__":
    unittest.main(verbosity=2)
