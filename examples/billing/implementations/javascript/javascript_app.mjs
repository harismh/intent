// Independent exact-decimal implementation using scaled integers.
export function decimal(raw) {
  if (!/^-?\d+(?:\.\d+)?$/.test(raw)) throw Error('Invalid decimal');
  const [whole, fraction = ''] = raw.split('.');
  return { integer: BigInt(whole + fraction), scale: fraction.length };
}
export function equalDecimal(a, b) {
  const x = decimal(a), y = decimal(b), scale = Math.max(x.scale,y.scale);
  return x.integer * 10n ** BigInt(scale-x.scale) === y.integer * 10n ** BigInt(scale-y.scale);
}
export function money(amount, currency='USD') {
  if (decimal(amount).integer < 0n || typeof currency !== 'string') throw Error('Invalid money');
  return {amount,currency};
}
export function createInvoice(amount) { return {amount:money(amount.amount,amount.currency),status:'draft'}; }
export function issueInvoice(invoice) {
  if (invoice.status !== 'draft' || decimal(invoice.amount.amount).integer < 0n) throw Error('Cannot issue invoice');
  return {...invoice,amount:{...invoice.amount},status:'issued',issued_at:new Date().toISOString()};
}
export function totalValues(values) {
  if (values.length === 0 && process.argv.includes('--fault-empty')) return {values,amount:null};
  const parts=values.map(decimal), scale=Math.max(0,...parts.map(p=>p.scale));
  const sum=parts.reduce((acc,p)=>acc+p.integer*10n**BigInt(scale-p.scale),0n);
  const digits=(sum<0n?-sum:sum).toString().padStart(scale+1,'0');
  return {values:[...values],amount:(sum<0n?'-':'')+(scale?digits.slice(0,-scale)+'.'+digits.slice(-scale):digits)};
}
export const recordMetric=(name,value)=>({name,value});
export const billing={CreateInvoice:createInvoice,IssueInvoice:issueInvoice};
export const calculation={TotalValues:totalValues};
export const metrics={RecordMetric:recordMetric};
