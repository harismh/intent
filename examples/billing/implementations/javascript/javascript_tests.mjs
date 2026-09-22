import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';
import * as app from './javascript_app.mjs';
const money=()=>{
  assert.deepEqual(app.money('12.50'),{amount:'12.50',currency:'USD'});
  assert(app.equalDecimal(app.money('12.50').amount,app.money('12.5').amount));
  assert.throws(()=>app.money('-1'));
};
const create=()=>{const amount=app.money('0');assert.deepEqual(app.createInvoice(amount),{amount,status:'draft'});};
const issue=()=>{
  const original=app.createInvoice(app.money('15.25')), result=app.issueInvoice(original);
  assert.equal(result.status,'issued');assert.deepEqual(result.amount,original.amount);assert(result.issued_at);
  assert.throws(()=>app.issueInvoice(result));
  assert.throws(()=>app.issueInvoice({status:'draft',amount:{amount:'-1',currency:'USD'}}));
  assert.equal(app.issueInvoice(app.createInvoice(app.money('0'))).status,'issued');
};
const invoice=()=>{create();issue();assert.deepEqual(Object.keys(app.issueInvoice(app.createInvoice(app.money('3')))).sort(),['amount','issued_at','status']);};
const surface=()=>{assert.deepEqual(Object.keys(app.billing).sort(),['CreateInvoice','IssueInvoice']);assert.equal(app.billing.IssueInvoice(app.billing.CreateInvoice(app.money('1'))).status,'issued');};
const totals=()=>{
  for(const [values,expected] of [[[],'0'],[['5','5'],'10'],[['100','200','50'],'350'],[['9007199254740993.005','0.005'],'9007199254740993.010'],[['-1.005','-1.005'],'-2.010'],[['0.005','-0.004'],'0.001'],[['1000000000000000000000000000000.1','-1000000000000000000000000000000'],'0.1']]){
    const result=app.totalValues(values);assert(app.equalDecimal(result.amount,expected));assert.deepEqual(result.values,values);
  }
};
const calculation=()=>{assert.deepEqual(Object.keys(app.calculation),['TotalValues']);assert(app.equalDecimal(app.calculation.TotalValues([]).amount,'0'));};
const metric=()=>assert.deepEqual(app.recordMetric('requests','2'),{name:'requests',value:'2'});
const metricSurface=()=>{assert.deepEqual(Object.keys(app.metrics),['RecordMetric']);assert.equal(app.metrics.RecordMetric('count','1').name,'count');};
const cases={'money.value':money,'billing.create':create,'billing.issue':issue,'billing.invoice':invoice,'billing.surface':surface,'arithmetic.sum':totals,'arithmetic.total':totals,'arithmetic.surface':calculation,'telemetry.record':metric,'telemetry.metric':metric,'telemetry.surface':metricSurface};
const request=JSON.parse(readFileSync(0,'utf8')), results=[];
for(const check of request.checks){
  let outcome='passed',details='Reviewed assertions passed';
  try{cases[check.id]();}catch(error){outcome='failed';details=String(error);}
  results.push({check_id:check.id,outcome,details});
}
process.stdout.write(JSON.stringify({schema:'intent-test-results/1',request_id:request.request_id,results}));
process.exitCode=results.every(r=>r.outcome==='passed')?0:1;
