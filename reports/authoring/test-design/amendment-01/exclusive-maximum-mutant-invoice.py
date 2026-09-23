"""Finite target implementation; independent tests fix the expected values."""
from decimal import Decimal, ROUND_HALF_UP

CENT = Decimal("0.01")
ZERO = Decimal("0.00")


def round_each_line(lines):
    if any(line >= Decimal("1000000") for line in lines):
        raise ValueError("incorrectly rejects the inclusive maximum")
    return sum((line.quantize(CENT, rounding=ROUND_HALF_UP) for line in lines), ZERO)


def round_after_sum(lines):
    if any(line >= Decimal("1000000") for line in lines):
        raise ValueError("incorrectly rejects the inclusive maximum")
    return sum(lines, ZERO).quantize(CENT, rounding=ROUND_HALF_UP)
