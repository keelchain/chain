/**
 * The wallet's Lightning code against a real stack (infra/dev/lightning-e2e.sh
 * left running): the observer's invoice API, a real invoice, real limits.
 * Skipped unless KEEL_LN_LIVE names the invoice API's base URL.
 *
 *   KEEL_LN_LIVE=http://127.0.0.1:7201 KEEL_LN_OWNER=<address> npx vitest run src/core/lightning.live.test.ts
 */
import { describe, expect, it } from 'vitest';
import { fetchLightningInfo, readInvoice, requestDepositInvoice } from './lightning';

const base = process.env['KEEL_LN_LIVE'];
const owner = process.env['KEEL_LN_OWNER'] ?? 'ab'.repeat(32);

describe.skipIf(!base)('lightning, live', () => {
  it('reads the limits and gets an invoice for exactly the amount asked', async () => {
    const info = await fetchLightningInfo(base!);
    expect(info.unavailable).toBeNull();
    expect(info.maxDepositSat).toBeGreaterThan(0);
    const invoice = await requestDepositInvoice(base!, owner, 21_000n);
    const read = readInvoice(invoice.paymentRequest);
    expect(read?.sats).toBe(21_000n);
    expect(invoice.expiresAt).toBeGreaterThan(Date.now() / 1000);
    // Written out for the script that pays it.
    console.log(`INVOICE ${invoice.paymentRequest}`);
  });

  it('is told why, in words, when the amount is more than the network can take', async () => {
    const info = await fetchLightningInfo(base!);
    await expect(requestDepositInvoice(base!, owner, BigInt(info.maxDepositSat!) + 1n)).rejects.toThrow(/most this node can take/i);
  });

  // KEEL_LN_INVOICES: real invoices as "<sats>:<invoice>", comma separated, e.g. from lncli addinvoice.
  it('reads real invoices from another node exactly', () => {
    for (const pair of (process.env['KEEL_LN_INVOICES'] ?? '').split(',').filter(Boolean)) {
      const [sats, invoice] = pair.split(':');
      expect(readInvoice(invoice!)?.sats, invoice).toBe(BigInt(sats!));
    }
  });
});
