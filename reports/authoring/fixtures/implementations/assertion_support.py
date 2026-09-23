"""Declared test helper, included in the review basis."""
from decimal import Decimal


def amounts(*values):
    return [Decimal(value) for value in values]


def assert_amount(case, actual, expected):
    case.assertEqual(actual, Decimal(expected))
    case.assertEqual(actual.as_tuple().exponent, -2, "result reports exactly two decimal places")
