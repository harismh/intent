"""One implementation of the Allium billing, telemetry and exact-total contracts."""
from copy import deepcopy
from datetime import datetime, timezone
from decimal import Decimal, localcontext


def money(amount, currency='USD'):
    value = Decimal(amount)
    if not value.is_finite() or value < 0 or not isinstance(currency, str):
        raise ValueError('Money requires a finite nonnegative amount and a string currency')
    return {'amount': str(value), 'currency': currency}


def create_invoice(amount):
    return {'amount': money(amount['amount'], amount['currency']), 'status': 'draft'}


def issue_invoice(invoice):
    if invoice['status'] != 'draft' or Decimal(invoice['amount']['amount']) < 0:
        raise ValueError('Invoice cannot be issued')
    result = deepcopy(invoice)
    result.update(status='issued', issued_at=datetime.now(timezone.utc).isoformat())
    return result


def total_values(values):
    decimals = [Decimal(v) for v in values]
    with localcontext() as ctx:
        ctx.prec = max(32, max((v.adjusted() for v in decimals), default=0) - min((v.as_tuple().exponent for v in decimals), default=0) + len(str(len(values))) + 3)
        return {'values': list(values), 'amount': str(sum(decimals, Decimal(0)))}


def record_metric(name, value):
    return {'name': name, 'value': value}


billing = {'CreateInvoice': create_invoice, 'IssueInvoice': issue_invoice}
calculation = {'TotalValues': total_values}
metrics = {'RecordMetric': record_metric}
