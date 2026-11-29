import { describe, expect, it } from 'vitest';
import { readInvoice, routingAllowance } from './lightning';

// The data part of an invoice is long; its content does not matter to the readable part.
const DATA = 'p' + 'q'.repeat(120);

describe('lightning invoices', () => {
  it('reads the amount with each multiplier, exactly', () => {
    expect(readInvoice(`lnbc250u1${DATA}`)).toEqual({ bitcoinNetwork: 'mainnet', sats: 25_000n });
    expect(readInvoice(`lnbc1m1${DATA}`)?.sats).toBe(100_000n);
    expect(readInvoice(`lnbc1500n1${DATA}`)?.sats).toBe(150n);
    expect(readInvoice(`lnbc10000p1${DATA}`)?.sats).toBe(1n);
    expect(readInvoice(`lnbc21${DATA}`)?.sats).toBe(200_000_000n);
  });

  it('tells the Bitcoin networks apart, longest prefix first', () => {
    expect(readInvoice(`lnbcrt250u1${DATA}`)?.bitcoinNetwork).toBe('regtest');
    expect(readInvoice(`lntbs250u1${DATA}`)?.bitcoinNetwork).toBe('signet');
    expect(readInvoice(`lntb250u1${DATA}`)?.bitcoinNetwork).toBe('testnet');
    expect(readInvoice(`LIGHTNING:LNBC250U1${DATA.toUpperCase()}`)?.bitcoinNetwork).toBe('mainnet');
  });

  it('reads an invoice without an amount as one that names none', () => {
    expect(readInvoice(`lnbc1${DATA}`)).toEqual({ bitcoinNetwork: 'mainnet', sats: null });
  });

  it('is not fooled by other text', () => {
    for (const no of ['', 'bc1qxy2kgdygjrsqtzq2n0yrf2493p83kkfjhx0wlh', 'lnbc250u1short', `lnxx250u1${DATA}`, `lnbc25x1${DATA}`, 'ab'.repeat(32)]) {
      expect(readInvoice(no), no).toBeNull();
    }
    // A fraction of a sat cannot be withdrawn from the chain.
    expect(readInvoice(`lnbc1p1${DATA}`)).toBeNull();
  });

  it('computes the routing allowance the chain locks', () => {
    expect(routingAllowance(12_000n, 50, 10)).toBe(60n);
    expect(routingAllowance(1_000n, 50, 10)).toBe(10n);
  });
});
