import { describe, expect, it } from 'vitest';
import { depositProblem } from './Lightning';

describe('lightning deposit amount', () => {
  const info = { maxDepositSat: 1_000_000, unavailable: null, invoiceExpirySecs: 3600 };
  it('takes whole sats up to what the network can take', () => {
    expect(depositProblem('', info)).toBeNull();
    expect(depositProblem('25000', info)).toBeNull();
    expect(depositProblem('1000000', info)).toBeNull();
    expect(depositProblem('1000001', info)).toContain('1,000,000 sats');
    expect(depositProblem('0', info)).toBe('Must be above zero.');
    expect(depositProblem('1.5', info)).toBe('A whole number of sats.');
    expect(depositProblem('abc', info)).toBe('A whole number of sats.');
  });
  it('sets no upper limit when the network names none', () => {
    expect(depositProblem('99999999', { ...info, maxDepositSat: null })).toBeNull();
    expect(depositProblem('99999999', null)).toBeNull();
  });
});
