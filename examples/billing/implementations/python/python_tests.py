"""Ordinary assertions reviewed against the Allium declarations named in targets.json."""
import json
import sys
from decimal import Decimal
import python_app as app


def rejects(fn):
    try:
        fn()
    except ValueError:
        return
    raise AssertionError('Expected rejection')


def money():
    assert app.money('12.50') == {'amount': '12.50', 'currency': 'USD'}
    assert Decimal(app.money('12.50')['amount']) == Decimal(app.money('12.5')['amount'])
    rejects(lambda: app.money('-1'))


def create():
    amount = app.money('0')
    invoice = app.create_invoice(amount)
    assert invoice == {'amount': amount, 'status': 'draft'}
    assert 'issued_at' not in invoice


def issue():
    original = app.create_invoice(app.money('15.25'))
    result = app.issue_invoice(original)
    assert result['status'] == 'issued' and result['amount'] == original['amount']
    assert result['issued_at']
    rejects(lambda: app.issue_invoice(result))
    rejects(lambda: app.issue_invoice({'status':'draft', 'amount': {'amount':'-1','currency':'USD'}}))
    assert app.issue_invoice(app.create_invoice(app.money('0')))['status'] == 'issued'


def invoice():
    create(); issue()
    issued = app.issue_invoice(app.create_invoice(app.money('3')))
    assert set(issued) == {'amount', 'status', 'issued_at'}


def surface():
    assert set(app.billing) == {'CreateInvoice','IssueInvoice'}
    assert app.billing['IssueInvoice'](app.billing['CreateInvoice'](app.money('1')))['status'] == 'issued'


def totals():
    cases = [([], '0'), (['5','5'], '10'), (['100','200','50'], '350'),
             (['9007199254740993.005','0.005'], '9007199254740993.010'),
             (['-1.005','-1.005'], '-2.010'), (['0.005','-0.004'], '0.001'),
             (['1000000000000000000000000000000.1','-1000000000000000000000000000000'], '0.1')]
    for values, expected in cases:
        result = app.total_values(values)
        assert Decimal(result['amount']) == Decimal(expected), (values,result)
        assert result['values'] == values


def calculation():
    assert set(app.calculation) == {'TotalValues'}
    assert Decimal(app.calculation['TotalValues']([])['amount']) == 0


def metric():
    assert app.record_metric('requests','2') == {'name':'requests','value':'2'}


def metric_surface():
    assert set(app.metrics) == {'RecordMetric'}
    assert app.metrics['RecordMetric']('count','1')['name'] == 'count'


CASES = {'money.value':money,'billing.create':create,'billing.issue':issue,'billing.invoice':invoice,
         'billing.surface':surface,'arithmetic.sum':totals,'arithmetic.total':totals,
         'arithmetic.surface':calculation,'telemetry.record':metric,'telemetry.metric':metric,'telemetry.surface':metric_surface}
request = json.load(sys.stdin)
results = []
for check in request['checks']:
    try:
        CASES[check['id']]()
        result = 'passed';details = 'Reviewed assertions passed'
    except Exception as exc:
        result = 'failed';details = type(exc).__name__ + ': ' + str(exc)
    results.append({'check_id':check['id'],'outcome':result,'details':details})
print(json.dumps({'schema':'intent-test-results/1','request_id':request['request_id'],'results':results}))
sys.exit(0 if all(r['outcome']=='passed' for r in results) else 1)
