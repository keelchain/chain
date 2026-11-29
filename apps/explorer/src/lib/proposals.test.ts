import { describe, expect, it } from 'vitest';
import { PROPOSAL_FORMS, buildKind, formFor, fromSmallest, spendProblem, toSmallest, type ChainContext } from './proposals';

const CTX: ChainContext = { decimals: { USDT: 6, KEEL: 6, 'BTC.BTC': 8 }, treasury: { USDT: 149_000_000n, KEEL: 9_995_000n } };

const A = 'ab'.repeat(32);
const B = 'cd'.repeat(32);

describe('proposal forms', () => {
  it('builds a treasury spend from an amount in whole units', () => {
    expect(buildKind('TreasurySpend', { to: A.toUpperCase(), asset: 'USDT', amount: ' 2.5 ' }, CTX)).toEqual({
      ok: true,
      kind: { TreasurySpend: { to: A, asset: 'USDT', amount: 2_500_000n } },
    });
    expect(formFor('TreasurySpend').title({ amount: '5', asset: 'KEEL' })).toBe('Pay 5 KEEL from the treasury');
  });

  it('refuses a bad recipient, a missing asset and every bad amount', () => {
    expect(buildKind('TreasurySpend', { to: 'abc', asset: 'USDT', amount: '1' }, CTX)).toMatchObject({ ok: false, error: expect.stringContaining('Recipient') });
    expect(buildKind('TreasurySpend', { to: A, asset: '', amount: '1' }, CTX)).toMatchObject({ ok: false, error: expect.stringContaining('Asset') });
    expect(buildKind('TreasurySpend', { to: A, asset: 'DOGE', amount: '1' }, CTX)).toMatchObject({ ok: false, error: expect.stringContaining('not a registered asset') });
    for (const amount of ['0', '0.0', '', '-1', '1e3', '1,5', '1.2345678', '149.000001', '150']) {
      expect(buildKind('TreasurySpend', { to: A, asset: 'USDT', amount }, CTX), amount).toMatchObject({ ok: false, error: expect.stringContaining('Amount') });
    }
    expect(buildKind('TreasurySpend', { to: A, asset: 'USDT', amount: '149' }, CTX)).toMatchObject({ ok: true });
    // An asset the treasury holds none of.
    expect(spendProblem('BTC.BTC', '0.1', CTX)).toBe('the treasury holds 0 BTC.BTC');
  });

  it('converts whole units exactly', () => {
    expect(toSmallest('0.00000001', 8)).toBe(1n);
    expect(toSmallest('123456789012345678.123456', 6)).toBe(123456789012345678123456n);
    expect(toSmallest('1.', 6)).toBeNull();
    expect(toSmallest('.5', 6)).toBeNull();
    expect(fromSmallest(149_000_000n, 6)).toBe('149');
    expect(fromSmallest(9_995_000n, 6)).toBe('9.995');
    expect(fromSmallest(1n, 8)).toBe('0.00000001');
    expect(fromSmallest(0n, 6)).toBe('0');
  });

  it('builds a parameter change as the old form did', () => {
    expect(buildKind('ParamChange', { key: 'quorum_bps', value: '4000' })).toEqual({ ok: true, kind: { ParamChange: { key: 'quorum_bps', value: 4000n } } });
  });

  it('reads member sets one per line and checks the observer threshold', () => {
    expect(buildKind('SetAttesters', { members: `${A}\n${B}\n` })).toEqual({ ok: true, kind: { SetAttesters: { members: [A, B] } } });
    expect(buildKind('SetAttesters', { members: `${A}, ${A}` })).toMatchObject({ ok: false, error: expect.stringContaining('twice') });
    expect(buildKind('SetArbitrators', { members: 'nope' })).toMatchObject({ ok: false });
    expect(buildKind('SetObservers', { members: `${A} ${B}`, threshold: '2' })).toEqual({ ok: true, kind: { SetObservers: { members: [A, B], threshold: 2 } } });
    expect(buildKind('SetObservers', { members: A, threshold: '2' })).toMatchObject({ ok: false, error: expect.stringContaining('Threshold') });
    expect(buildKind('SetObservers', { members: A, threshold: '0' })).toMatchObject({ ok: false });
  });

  it('builds the remaining field forms', () => {
    expect(buildKind('BanArbitrator', { member: A })).toEqual({ ok: true, kind: { BanArbitrator: { member: A } } });
    expect(buildKind('RegisterAsset', { asset: 'ETH.USDC', decimals: '6' })).toEqual({ ok: true, kind: { RegisterAsset: { asset: 'ETH.USDC', decimals: 6 } } });
    expect(buildKind('RegisterAsset', { asset: 'X', decimals: '31' })).toMatchObject({ ok: false });
    expect(buildKind('SetTokenContract', { asset: 'ETH.USDT', contract: '0xDAC17F958D2ee523a2206206994597C13D831ec7' })).toEqual({
      ok: true,
      kind: { SetTokenContract: { asset: 'ETH.USDT', contract: 'dac17f958d2ee523a2206206994597c13d831ec7' } },
    });
    expect(buildKind('SetStableBasket', { asset: 'TRON.USDT', cap: '5', enabled: 'true' })).toEqual({ ok: true, kind: { SetStableBasket: { asset: 'TRON.USDT', cap: 5n, enabled: true } } });
    expect(buildKind('SetStableBasket', { asset: 'TRON.USDT', cap: '5' })).toMatchObject({ ok: true, kind: { SetStableBasket: { enabled: false } } });
    expect(buildKind('DelistPair', { symbol: 'BTC-USDT' })).toEqual({ ok: true, kind: { DelistPair: { symbol: 'BTC-USDT' } } });
    expect(buildKind('PauseModule', { module: 'markets', until_height: '900' })).toEqual({ ok: true, kind: { PauseModule: { module: 'markets', until_height: 900n } } });
    expect(buildKind('PauseModule', { module: 'everything', until_height: '900' })).toMatchObject({ ok: false });
    expect(buildKind('SoftwareUpgrade', { version: '0.3.0', height: '5000' })).toEqual({ ok: true, kind: { SoftwareUpgrade: { version: '0.3.0', height: 5000n } } });
  });

  it('passes any kind through as JSON and refuses what is not one kind', () => {
    expect(buildKind('Json', { json: '{"DelistPair":{"symbol":"BTC-USDT"}}' })).toEqual({ ok: true, kind: { DelistPair: { symbol: 'BTC-USDT' } } });
    for (const bad of ['', 'not json', '[]', '{}', '{"A":1,"B":2}']) expect(buildKind('Json', { json: bad })).toMatchObject({ ok: false });
  });

  it('gives every form a label, a summary and a title', () => {
    expect(new Set(PROPOSAL_FORMS.map((f) => f.kind)).size).toBe(PROPOSAL_FORMS.length);
    for (const f of PROPOSAL_FORMS) {
      expect(f.label.length).toBeGreaterThan(3);
      expect(f.summary.length).toBeGreaterThan(10);
      expect(typeof f.title(Object.fromEntries(f.fields.map((x) => [x.name, '1'])))).toBe('string');
    }
  });

  it('builds a text proposal as the bare name the chain takes', () => {
    expect(buildKind('Text', {})).toEqual({ ok: true, kind: 'Text' });
    expect(formFor('Text').title({})).toBe('');
  });

  it('takes a token contract of exactly 20 bytes', () => {
    expect(buildKind('SetTokenContract', { asset: 'ETH.USDT', contract: 'dac17f' })).toMatchObject({ ok: false, error: expect.stringContaining('20 bytes') });
  });

  it('pauses any module an action belongs to, but not governance', () => {
    for (const module of ['market_p2p', 'custody', 'clients', 'staking']) {
      expect(buildKind('PauseModule', { module, until_height: '9000' })).toEqual({ ok: true, kind: { PauseModule: { module, until_height: 9000n } } });
    }
    expect(buildKind('PauseModule', { module: 'gov', until_height: '9000' })).toMatchObject({ ok: false });
  });
});
