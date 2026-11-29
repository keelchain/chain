import { describe, expect, it } from 'vitest';
import { decodeAction, sessionSentence } from './decode';

const ADDR = '1de352e44cd333672593f2334a730e180aaf290de89aa16d480de594e34e2961';

function field(d: ReturnType<typeof decodeAction>, name: string) {
  const f = d.fields.find((x) => x.name === name);
  if (!f) throw new Error(`missing field ${name} in ${d.fields.map((x) => x.name).join(',')}`);
  return f.field;
}

describe('decodeAction', () => {
  it('SwapCustody into the market, with the backing warning', () => {
    const d = decodeAction({ SwapCustody: { asset: 'BTC.BTC', amount: '250000', to: 'deposit', on_behalf_of: null } });
    expect(d.label).toBe('Swap custody');
    expect(d.summary).toBe('Move 0.0025 BTC.BTC from custody into the market');
    expect(field(d, 'Direction')).toMatchObject({ k: 'badge', value: 'Into the market' });
    expect(d.warning).toMatch(/only what backs it changes/);
    const back = decodeAction({ SwapCustody: { asset: 'BTC.BTC', amount: 250000, to: 'custody', on_behalf_of: ADDR } });
    expect(back.summary).toBe(`Return 0.0025 BTC.BTC from the market into custody for ${ADDR.slice(0, 8)}…`);
    expect(field(back, 'On behalf of')).toEqual({ k: 'address', value: ADDR });
  });

  it('WithdrawCustody warns like Withdraw', () => {
    const d = decodeAction({ WithdrawCustody: { asset: 'BTC.BTC', to: 'bcrt1qexample', amount: '100000' } });
    expect(d.summary).toBe('Withdraw 0.001 BTC.BTC from custody to bcrt1qexample');
    expect(field(d, 'Destination')).toEqual({ k: 'external', chain: 'BTC', value: 'bcrt1qexample' });
    expect(d.warning).toMatch(/custodian/);
  });

  it('RotateCustodyVault now and at a height', () => {
    const now = decodeAction({ RotateCustodyVault: { chain: 'BTC', public_key: '02ab', chain_code: 'cc', signer_url: 'https://signer.example/sign', activate_at: null } });
    expect(now.summary).toBe('Rotate your BTC vault to a fresh key now');
    expect(now.warning).toMatch(/new key/);
    const later = decodeAction({ RotateCustodyVault: { chain: 'ETH', public_key: '02ab', chain_code: 'cc', signer_url: 'https://signer.example/sign', activate_at: 5000 } });
    expect(later.summary).toBe('Rotate your ETH vault to a fresh key at height 5000');
    expect(field(later, 'Activate at height')).toEqual({ k: 'number', value: '5000' });
  });

  it('SetOfferArbitrators lists the names and reads clearing', () => {
    const d = decodeAction({ SetOfferArbitrators: { offer_id: 9, arbitrators: [ADDR, ADDR] } });
    expect(d.summary).toBe('Name 2 arbitrators on offer #9');
    expect(field(d, 'Arbitrator 2')).toEqual({ k: 'address', value: ADDR });
    expect(decodeAction({ SetOfferArbitrators: { offer_id: 9, arbitrators: [] } }).summary).toBe('Clear the arbitrators on offer #9');
    expect(decodeAction({ ChooseArbitrator: { trade_id: 4, arbitrator: ADDR } }).summary).toBe('Choose the arbitrator for trade #4');
  });

  it('SetClientFee shows percentages', () => {
    const d = decodeAction({ SetClientFee: { p2p_bps: 50, taker_bps: 10, withdraw_bps: 25 } });
    expect(d.summary).toBe('Set retail fees: P2P 0.50%, taker 0.10%, withdraw 0.25%');
  });

  it('Transfer with KEEL decimals', () => {
    const d = decodeAction({ Transfer: { to: ADDR, asset: 'KEEL', amount: '1500000', memo: 'rent' } });
    expect(d.kind).toBe('Transfer');
    expect(d.summary).toBe('Send 1.5 KEEL to 1de352e4…4e2961');
    expect(field(d, 'Amount')).toEqual({ k: 'amount', value: '1500000', asset: 'KEEL', formatted: '1.5 KEEL' });
    expect(field(d, 'To')).toEqual({ k: 'address', value: ADDR });
    expect(field(d, 'Memo')).toEqual({ k: 'text', value: 'rent' });
    expect(d.warning).toMatch(/sends funds/);
  });

  it('Transfer with 18-decimal ETH and bigint amount', () => {
    const d = decodeAction({ Transfer: { to: ADDR, asset: 'ETH.ETH', amount: 1_250_000_000_000_000_000n } });
    expect(field(d, 'Amount')).toMatchObject({ formatted: '1.25 ETH.ETH' });
  });

  it('PlaceOrder uses base decimals for quantity and quote decimals for price', () => {
    const d = decodeAction({ PlaceOrder: { pair: 'BTC-USDT', side: 'buy', order_type: 'limit', price: 65000_000000, quantity: 5_000_000, quote_budget: null, client_id: 7 } });
    expect(d.summary).toBe('Buy 0.05 BTC at 65,000 USDT on BTC-USDT');
    expect(field(d, 'Price')).toMatchObject({ k: 'price', formatted: '65,000 USDT', pair: 'BTC-USDT' });
    expect(field(d, 'Quantity')).toMatchObject({ formatted: '0.05 BTC', asset: 'BTC', value: '5000000' });
    expect(field(d, 'Side')).toMatchObject({ k: 'badge', value: 'Buy', tone: 'good' });
    expect(field(d, 'Client id')).toEqual({ k: 'number', value: '7' });
    const m = decodeAction({ PlaceOrder: { pair: 'BTC-USDT', side: 'sell', order_type: 'market', quantity: '100000000' } });
    expect(m.summary).toBe('Sell 1 BTC at market on BTC-USDT');
  });

  it('ReleaseTrade', () => {
    const d = decodeAction({ ReleaseTrade: { trade_id: 123 } });
    expect(d.label).toBe('Release escrow');
    expect(d.summary).toBe('Release escrow of trade #123');
    expect(field(d, 'Trade')).toEqual({ k: 'id', what: 'trade', id: '123' });
    expect(d.warning).toMatch(/releases escrowed funds/);
  });

  it('Withdraw with 8-decimal BTC', () => {
    const d = decodeAction({ Withdraw: { asset: 'BTC.BTC', to: 'bc1qxyz', amount: '5000000' } });
    expect(d.summary).toBe('Withdraw 0.05 BTC.BTC to bc1qxyz');
    expect(field(d, 'Destination')).toEqual({ k: 'external', chain: 'BTC', value: 'bc1qxyz' });
    expect(field(d, 'Amount')).toMatchObject({ formatted: '0.05 BTC.BTC' });
  });

  it('BuyPlan and SetPlanRenewal name the tier', () => {
    expect(decodeAction({ BuyPlan: { tier: 2 } }).summary).toBe('Buy client plan, tier 2');
    expect(decodeAction({ SetPlanRenewal: { tier: 1 } }).summary).toBe('Renew the client plan at tier 1');
    expect(decodeAction({ SetPlanRenewal: { tier: 0 } }).summary).toBe('Stop renewing the client plan');
  });

  it('RegisterCustodyVaults names the networks', () => {
    const v = (chain: string) => ({ chain, epoch: 1, public_key: '02' + 'ab'.repeat(32), chain_code: 'cd'.repeat(32), signer_url: 'https://s.example.com' });
    const d = decodeAction({ RegisterCustodyVaults: [v('Bitcoin'), v('Tron')] });
    expect(d.summary).toBe('Register your custody vaults on 2 networks');
    expect(d.fields[0]).toEqual({ name: 'Networks', field: { k: 'text', value: 'Bitcoin, Tron' } });
  });

  it('LockBudget / UnlockBudget in KEEL', () => {
    const d = decodeAction({ LockBudget: { amount: 25_000_000 } });
    expect(d.summary).toBe('Lock 25 KEEL as action budget');
    expect(field(d, 'Amount')).toMatchObject({ formatted: '25 KEEL' });
    expect(d.warning).toMatch(/locks KEEL/);
    expect(decodeAction({ UnlockBudget: { amount: '1000000' } }).summary).toBe('Unlock 1 KEEL of action budget');
  });

  it('AuthorizeSessionKey explains scope and expiry in plain words', () => {
    const exp = 1_800_000_000;
    const d = decodeAction({ AuthorizeSessionKey: { key: ADDR, scope: 3, expires_at: exp } });
    expect(d.label).toBe('Authorize session key');
    expect(d.summary).toBe(sessionSentence(['markets', 'p2p_manage'], exp, 'the session key'));
    expect(d.summary).toMatch(/^Allow the session key to place and cancel orders, and create, update, pause and close P2P offers and mark trades as paid for you until .+\. It can never move funds\.$/);
    expect(field(d, 'Session key')).toEqual({ k: 'address', value: ADDR });
    expect(field(d, 'Scope bits')).toEqual({ k: 'number', value: '3' });
    expect(field(d, 'Can move funds')).toMatchObject({ value: 'Never' });
    expect(decodeAction({ AuthorizeSessionKey: { key: ADDR, scope: 1, expires_at: exp } }).fields.find((f) => f.name === 'Allowed to')?.field).toEqual({ k: 'text', value: 'place and cancel orders' });
    expect(d.warning).toBeUndefined();
  });

  it('falls back to a generic listing for unknown kinds and unit variants', () => {
    expect(decodeAction('ClaimRewards').summary).toBe('Claim staking rewards');
    const d = decodeAction({ SomethingNew: { foo: 1, bar: true } });
    expect(d.kind).toBe('SomethingNew');
    expect(d.fields).toEqual([{ name: 'Foo', field: { k: 'text', value: '1' } }, { name: 'Bar', field: { k: 'bool', value: true } }]);
  });
});

describe('client profile', () => {
  it('decodes SetClientProfile with the name and only the fields that are set', () => {
    const v = decodeAction({ SetClientProfile: { name: 'Acme Exchange', website: 'acme.example', logo: '' } });
    expect(v.label).toBe('Set client profile');
    expect(v.summary).toBe('Set the public profile to Acme Exchange');
    expect(v.fields.map((f) => f.name)).toEqual(['Name', 'Website']);
  });
});

describe('lightning withdrawal', () => {
  it('says a withdrawal to an invoice goes over Lightning', () => {
    const invoice = `lnbc120u1p${'q'.repeat(120)}`;
    expect(decodeAction({ Withdraw: { asset: 'BTC.BTC', to: invoice, amount: 12000 } }).summary).toBe('Withdraw 0.00012 BTC.BTC over Lightning');
    expect(decodeAction({ Withdraw: { asset: 'BTC.BTC', to: 'bc1qxy2kgdygjrsqtzq2n0yrf2493p83kkfjhx0wlh', amount: 12000 } }).summary).toContain('to bc1q');
  });
});
