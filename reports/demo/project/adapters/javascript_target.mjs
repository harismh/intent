// Independent exact decimal addition. No floating-point conversion of values.
import { readFileSync } from 'node:fs';

function sum(values) {
  if (values.length === 0 && process.argv.includes('--legacy-empty')) return null;
  const parts = values.map(value => {
    const raw = value.$decimal;
    if (!/^-?\d+(?:\.\d+)?$/.test(raw)) throw new Error('Invalid decimal');
    const [whole, fraction = ''] = raw.split('.');
    return { integer: BigInt(whole + fraction), scale: fraction.length };
  });
  const scale = Math.max(0, ...parts.map(p => p.scale));
  const total = parts.reduce((acc, p) => acc + p.integer * 10n ** BigInt(scale - p.scale), 0n);
  const sign = total < 0n ? '-' : '';
  const digits = (total < 0n ? -total : total).toString().padStart(scale + 1, '0');
  return { $decimal: sign + (scale ? digits.slice(0, -scale) + '.' + digits.slice(-scale) : digits) };
}

try {
  const request = JSON.parse(readFileSync(0, 'utf8'));
  if (request.protocol !== 'intent-json/1') throw new Error('Unsupported protocol');
  let value;
  if (request.operation === 'sum') value = sum(request.inputs.values);
  else if (request.operation === 'finalize') value = { ...request.inputs.invoice, status: 'finalized' };
  else if (request.operation === 'cancel') value = { ...request.inputs.invoice, status: 'cancelled' };
  else throw new Error('Unknown operation');
  process.stdout.write(JSON.stringify({ ok: true, value }));
} catch (error) {
  process.stdout.write(JSON.stringify({ ok: false, error: error.message }));
}
