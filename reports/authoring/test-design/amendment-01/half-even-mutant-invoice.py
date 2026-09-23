"""Finite target implementation; independent tests fix the expected values."""
from decimal import Decimal, ROUND_HALF_UP, ROUND_HALF_EVEN

CENT = Decimal("0.01")
ZERO = Decimal("0.00")


def round_each_line(lines):
    return sum((line.quantize(CENT, rounding=ROUND_HALF_UP) for line in lines), ZERO)


def round_after_sum(lines):
    return sum(lines, ZERO).quantize(CENT, rounding=ROUND_HALF_EVEN)
