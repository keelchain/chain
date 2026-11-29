/**
 * Decodes an action (the node's externally tagged JSON) into a labelled,
 * human-readable view for the approval screen. Same approach as
 * apps/explorer/src/lib/decode.ts, trimmed to what a wallet shows. Unknown
 * kinds fall back to a generic key/value listing.
 */
import { readInvoice } from './lightning';
import { untag } from './actions';
import { decimalsOf, formatAmount, formatDate, formatDuration, sentence, splitPair } from './format';
import { scopesFromBits } from './actions';
import type { SessionScope } from '../inpage/types';

export type Field =
  | { k: 'address'; value: string }
  | { k: 'amount'; value: string; asset: string; formatted: string }
  | { k: 'price'; value: string; pair: string; formatted: string }
  | { k: 'asset'; value: string }
  | { k: 'pair'; value: string }
  | { k: 'id'; what: 'offer' | 'trade' | 'order' | 'proposal'; id: string }
  | { k: 'hash'; value: string }
  | { k: 'external'; chain: string; value: string }
  | { k: 'number'; value: string }
  | { k: 'bool'; value: boolean }
  | { k: 'text'; value: string }
  | { k: 'timestamp'; value: number; formatted: string }
  | { k: 'duration'; seconds: number; formatted: string }
  | { k: 'badge'; value: string; tone: 'good' | 'warn' | 'bad' | 'neutral' }
  | { k: 'json'; value: unknown };

export interface NamedField {
  name: string;
  field: Field;
}

export interface DecodedAction {
  kind: string;
  label: string;
  /** One-line human summary, e.g. "Send 0.05 BTC.BTC to 3a1f…". */
  summary: string;
  fields: NamedField[];
  /** Plain-words warning shown for actions that move or lock funds. */
  warning?: string;
}

export const ACTION_LABELS: Record<string, string> = {
  Transfer: 'Transfer',
  PlaceOrder: 'Place order',
  CancelOrder: 'Cancel order',
  HouseQuote: 'House quote',
  BuyBudget: 'Buy action budget',
  CreateOffer: 'Create offer',
  UpdateOffer: 'Update offer',
  PauseOffer: 'Pause offer',
  CloseOffer: 'Close offer',
  StartTrade: 'Start trade',
  MarkPaid: 'Mark paid',
  ReleaseTrade: 'Release escrow',
  CancelTrade: 'Cancel trade',
  OpenDispute: 'Open dispute',
  SubmitEvidence: 'Submit evidence',
  RuleDispute: 'Rule dispute',
  RequestDepositAddress: 'Request deposit address',
  Withdraw: 'Withdraw',
  MintStable: 'Mint USDT',
  BurnStable: 'Redeem USDT',
  Bond: 'Bond',
  Unbond: 'Unbond',
  Delegate: 'Delegate',
  Undelegate: 'Undelegate',
  ClaimRewards: 'Claim rewards',
  Propose: 'Propose',
  Vote: 'Vote',
  ExecuteProposal: 'Execute proposal',
  Attest: 'Attest tier',
  LockBudget: 'Lock budget',
  UnlockBudget: 'Unlock budget',
  AuthorizeSessionKey: 'Authorize session key',
  RevokeSessionKey: 'Revoke session key',
  SetClientFee: 'Set client fees',
  BuyPlan: 'Buy client plan',
  SetPlanRenewal: 'Set plan renewal',
  SetClientProfile: 'Set client profile',
  Unjail: 'Leave jail',
  BackObserver: 'Back an observer',
  RegisterCustodyVault: 'Register custody vault',
  RequestCustodyAddress: 'Request custody address',
  WithdrawCustody: 'Withdraw from custody',
  WithdrawCustodyStable: 'Withdraw USDT from custody',
  WithdrawCustodyFor: 'Pay out from custody',
  SwapCustody: 'Swap custody',
  TransferCustody: 'Transfer in custody',
  SetOfferArbitrators: 'Name offer arbitrators',
  ChooseArbitrator: 'Choose arbitrator',
  RotateCustodyVault: 'Rotate custody vault',
  CancelCustodyRotation: 'Cancel vault rotation',
  RetireCustodyGeneration: 'Retire vault generation',
};

export function actionLabel(kind: string): string {
  return ACTION_LABELS[kind] ?? sentence(kind);
}

const MOVES_FUNDS: Record<string, string> = {
  Transfer: 'This sends funds out of your account.',
  Withdraw: 'This sends funds out of the chain to an external address.',
  ReleaseTrade: 'This releases escrowed funds to the buyer. Only approve after you received the payment.',
  LockBudget: 'This locks KEEL in your budget; it can be unlocked later.',
  BuyPlan: 'This pays the plan fee in USDT from your account now, and again at each renewal.',
  StartTrade: 'This locks the trade amount in escrow.',
  MintStable: 'This converts reserve assets into USDT.',
  BurnStable: 'This converts USDT into a reserve asset.',
  Bond: 'This locks KEEL as a bond.',
  Delegate: 'This delegates KEEL to a validator.',
  WithdrawCustodyStable: 'This sends USDT out of the chain to an external address, paid from your custodian\'s vault on the network you chose.',
  WithdrawCustody: 'This sends funds out of the chain to an external address, paid from your custodian\'s vault.',
  TransferCustody: 'This sends a custody balance to another account of the same exchange.',
  SwapCustody: 'This moves a balance between your custodian\'s vault and the network vault. The amount stays yours; only what backs it changes.',
  RotateCustodyVault: 'This moves your vault to a new key. New deposit addresses are issued; the old ones keep working while the old key drains.',
};

function str(v: unknown): string {
  if (v === null || v === undefined) return '';
  if (typeof v === 'string') return v;
  if (typeof v === 'number' || typeof v === 'boolean' || typeof v === 'bigint') return String(v);
  if (Array.isArray(v) && v.every((x) => typeof x === 'number')) return (v as number[]).map((x) => x.toString(16).padStart(2, '0')).join('');
  return JSON.stringify(v);
}

function amountStr(v: unknown): string {
  if (typeof v === 'number') return String(Math.trunc(v));
  if (typeof v === 'bigint') return v.toString();
  return str(v);
}

function present(v: unknown): boolean {
  return v !== null && v !== undefined;
}

function amount(value: unknown, asset: string): Field {
  const raw = amountStr(value);
  return { k: 'amount', value: raw, asset, formatted: `${formatAmount(raw, decimalsOf(asset))} ${asset}` };
}

function price(value: unknown, pair: string): Field {
  const raw = amountStr(value);
  const { quote } = splitPair(pair);
  return { k: 'price', value: raw, pair, formatted: `${formatAmount(raw, decimalsOf(quote))} ${quote}` };
}

function id(what: 'offer' | 'trade' | 'order' | 'proposal', v: unknown): Field {
  return { k: 'id', what, id: amountStr(v) };
}

function genericFields(p: Record<string, unknown>): NamedField[] {
  return Object.entries(p).map(([name, value]) => ({
    name: sentence(name),
    field: typeof value === 'object' && value !== null ? { k: 'json', value } : typeof value === 'boolean' ? { k: 'bool', value } : { k: 'text', value: str(value) },
  }));
}

function offerSpecFields(spec: Record<string, unknown>): NamedField[] {
  const asset = str(spec['asset']);
  const sell = str(spec['side']) === 'sell';
  const out: NamedField[] = [
    { name: 'Side', field: { k: 'badge', value: sell ? 'Sell' : 'Buy', tone: sell ? 'bad' : 'good' } },
    { name: 'Asset', field: { k: 'asset', value: asset } },
    { name: 'Fiat', field: { k: 'text', value: str(spec['fiat_currency']) } },
    { name: 'Payment method', field: { k: 'text', value: str(spec['payment_method']) } },
    { name: 'Margin', field: { k: 'text', value: `${(Number(spec['margin_bps'] ?? 0) / 100).toFixed(2)}%` } },
  ];
  if (present(spec['fixed_price'])) out.push({ name: 'Fixed price (fiat minor units)', field: { k: 'number', value: amountStr(spec['fixed_price']) } });
  out.push({ name: 'Min amount', field: amount(spec['min_amount'], asset) });
  out.push({ name: 'Max amount', field: amount(spec['max_amount'], asset) });
  const win = Number(spec['payment_window_secs'] ?? 0);
  out.push({ name: 'Payment window', field: { k: 'duration', seconds: win, formatted: formatDuration(win) } });
  if (spec['country']) out.push({ name: 'Country', field: { k: 'text', value: str(spec['country']) } });
  out.push({ name: 'Minimum tier', field: { k: 'number', value: str(spec['min_tier']) } });
  if (spec['terms']) out.push({ name: 'Terms', field: { k: 'text', value: str(spec['terms']) } });
  if (present(spec['instructions_hash'])) out.push({ name: 'Instructions hash', field: { k: 'hash', value: str(spec['instructions_hash']) } });
  return out;
}

/** Plain-words description of what a session scope allows. */
export function scopeWords(scopes: readonly SessionScope[]): string {
  const parts: string[] = [];
  if (scopes.includes('markets')) parts.push('place and cancel orders');
  if (scopes.includes('p2p_manage')) parts.push('create, update, pause and close P2P offers and mark trades as paid');
  return parts.join(', and ');
}

/** "Allow this site to place and cancel orders for you until 9 Sep 2026, 14:05. It can never move funds." */
export function sessionSentence(scopes: readonly SessionScope[], expiresAt: number, who = 'this site'): string {
  return `Allow ${who} to ${scopeWords(scopes)} for you until ${formatDate(expiresAt)}. It can never move funds.`;
}

export function decodeAction(action: unknown): DecodedAction {
  const [kind, p] = untag(action);
  const label = actionLabel(kind);
  const view = (summary: string, fields: NamedField[]): DecodedAction => {
    const warning = MOVES_FUNDS[kind];
    return warning ? { kind, label, summary, fields, warning } : { kind, label, summary, fields };
  };

  switch (kind) {
    case 'Transfer': {
      const asset = str(p['asset']);
      const to = str(p['to']);
      const fields: NamedField[] = [
        { name: 'To', field: { k: 'address', value: to } },
        { name: 'Amount', field: amount(p['amount'], asset) },
      ];
      if (p['memo']) fields.push({ name: 'Memo', field: { k: 'text', value: str(p['memo']) } });
      return view(`Send ${formatAmount(amountStr(p['amount']), decimalsOf(asset))} ${asset} to ${to.slice(0, 8)}…${to.slice(-6)}`, fields);
    }
    case 'PlaceOrder': {
      const pair = str(p['pair']);
      const side = str(p['side']);
      const type = str(p['order_type']);
      const { base, quote } = splitPair(pair);
      const fields: NamedField[] = [
        { name: 'Pair', field: { k: 'pair', value: pair } },
        { name: 'Side', field: { k: 'badge', value: side === 'sell' ? 'Sell' : 'Buy', tone: side === 'sell' ? 'bad' : 'good' } },
        { name: 'Type', field: { k: 'badge', value: type === 'market' ? 'Market' : 'Limit', tone: 'neutral' } },
      ];
      if (present(p['price'])) fields.push({ name: 'Price', field: price(p['price'], pair) });
      if (present(p['quantity'])) fields.push({ name: 'Quantity', field: amount(p['quantity'], base) });
      if (present(p['quote_budget'])) fields.push({ name: 'Quote budget', field: amount(p['quote_budget'], quote) });
      if (present(p['client_id'])) fields.push({ name: 'Client id', field: { k: 'number', value: amountStr(p['client_id']) } });
      const qty = present(p['quantity']) ? `${formatAmount(amountStr(p['quantity']), decimalsOf(base))} ${base}` : present(p['quote_budget']) ? `up to ${formatAmount(amountStr(p['quote_budget']), decimalsOf(quote))} ${quote} of ${base}` : base;
      const at = present(p['price']) ? ` at ${formatAmount(amountStr(p['price']), decimalsOf(quote))} ${quote}` : ' at market';
      return view(`${side === 'sell' ? 'Sell' : 'Buy'} ${qty}${at} on ${pair}`, fields);
    }
    case 'CancelOrder':
      return view(`Cancel order #${amountStr(p['order_id'])}`, [{ name: 'Order', field: id('order', p['order_id']) }]);
    case 'BuyBudget':
      return view(`Buy ${amountStr(p['actions'])} actions of budget`, [{ name: 'Actions', field: { k: 'number', value: amountStr(p['actions']) } }]);
    case 'CreateOffer':
      return view(`Create ${str(p['side'])} offer for ${str(p['asset'])}`, offerSpecFields(p));
    case 'UpdateOffer': {
      const spec = (p['spec'] as Record<string, unknown> | undefined) ?? {};
      return view(`Update offer #${amountStr(p['offer_id'])}`, [{ name: 'Offer', field: id('offer', p['offer_id']) }, ...offerSpecFields(spec)]);
    }
    case 'PauseOffer': {
      const paused = Boolean(p['paused']);
      return { kind, label: paused ? 'Pause offer' : 'Resume offer', summary: `${paused ? 'Pause' : 'Resume'} offer #${amountStr(p['offer_id'])}`, fields: [{ name: 'Offer', field: id('offer', p['offer_id']) }, { name: 'Paused', field: { k: 'bool', value: paused } }] };
    }
    case 'CloseOffer':
      return view(`Close offer #${amountStr(p['offer_id'])}`, [{ name: 'Offer', field: id('offer', p['offer_id']) }]);
    case 'StartTrade':
      return view(`Start trade on offer #${amountStr(p['offer_id'])}`, [
        { name: 'Offer', field: id('offer', p['offer_id']) },
        { name: 'Amount (smallest units)', field: { k: 'number', value: amountStr(p['amount']) } },
        { name: 'Fiat amount (minor units)', field: { k: 'number', value: amountStr(p['fiat_amount']) } },
        { name: 'Instructions hash', field: { k: 'hash', value: str(p['instructions_hash']) } },
      ]);
    case 'MarkPaid': {
      const fields: NamedField[] = [{ name: 'Trade', field: id('trade', p['trade_id']) }];
      if (present(p['proof_hash'])) fields.push({ name: 'Payment proof hash', field: { k: 'hash', value: str(p['proof_hash']) } });
      return view(`Mark trade #${amountStr(p['trade_id'])} as paid`, fields);
    }
    case 'ReleaseTrade':
      return view(`Release escrow of trade #${amountStr(p['trade_id'])}`, [{ name: 'Trade', field: id('trade', p['trade_id']) }]);
    case 'CancelTrade':
      return view(`Cancel trade #${amountStr(p['trade_id'])}`, [{ name: 'Trade', field: id('trade', p['trade_id']) }]);
    case 'OpenDispute':
    case 'SubmitEvidence':
      return view(`${label} on trade #${amountStr(p['trade_id'])}`, [
        { name: 'Trade', field: id('trade', p['trade_id']) },
        { name: 'Evidence hash', field: { k: 'hash', value: str(p['evidence_hash']) } },
      ]);
    case 'RequestDepositAddress':
      return view(`Request ${str(p['chain'])} deposit address`, [{ name: 'Chain', field: { k: 'text', value: str(p['chain']) } }]);
    case 'WithdrawStable': {
      const via = str(p['via']);
      const chain = via.split('.')[0] ?? '';
      return view(`Withdraw ${formatAmount(amountStr(p['amount']), 6)} USDT as ${via} to ${str(p['to'])}`, [
        { name: 'Amount', field: amount(p['amount'], 'USDT') },
        { name: 'Paid out in', field: { k: 'asset', value: via } },
        { name: 'Destination', field: { k: 'external', chain, value: str(p['to']) } },
      ]);
    }
    case 'Withdraw': {
      const asset = str(p['asset']);
      const chain = asset.split('.')[0] ?? '';
      // A Lightning invoice as the destination: paid within seconds by an observer's node.
      const lightning = asset === 'BTC.BTC' && readInvoice(str(p['to'])) !== null;
      return view(lightning ? `Withdraw ${formatAmount(amountStr(p['amount']), decimalsOf(asset))} ${asset} over Lightning` : `Withdraw ${formatAmount(amountStr(p['amount']), decimalsOf(asset))} ${asset} to ${str(p['to'])}`, [
        { name: 'Asset', field: { k: 'asset', value: asset } },
        { name: 'Amount', field: amount(p['amount'], asset) },
        { name: 'Destination', field: { k: 'external', chain, value: str(p['to']) } },
      ]);
    }
    case 'MintStable':
      return view(`Mint USDT from ${str(p['asset'])}`, [
        { name: 'Reserve asset', field: { k: 'asset', value: str(p['asset']) } },
        { name: 'Amount', field: amount(p['amount'], str(p['asset'])) },
      ]);
    case 'BurnStable':
      return view(`Redeem USDT into ${str(p['asset'])}`, [
        { name: 'Burned', field: amount(p['amount'], 'USDT') },
        { name: 'Redeemed into', field: { k: 'asset', value: str(p['asset']) } },
      ]);
    case 'Bond': {
      const fields: NamedField[] = [
        { name: 'Role', field: { k: 'badge', value: str(p['role']), tone: 'neutral' } },
        { name: 'Amount', field: amount(p['amount'], 'KEEL') },
      ];
      if (present(p['consensus_key'])) fields.push({ name: 'Consensus key', field: { k: 'hash', value: str(p['consensus_key']) } });
      return view(`Bond ${formatAmount(amountStr(p['amount']), 6)} KEEL as ${str(p['role']).toLowerCase()}`, fields);
    }
    case 'Unbond':
      return view(`Unbond ${formatAmount(amountStr(p['amount']), 6)} KEEL (${str(p['role']).toLowerCase()})`, [
        { name: 'Role', field: { k: 'badge', value: str(p['role']), tone: 'neutral' } },
        { name: 'Amount', field: amount(p['amount'], 'KEEL') },
      ]);
    case 'Delegate':
    case 'Undelegate':
      return view(`${label} ${formatAmount(amountStr(p['amount']), 6)} KEEL`, [
        { name: 'Validator', field: { k: 'address', value: str(p['validator']) } },
        { name: 'Amount', field: amount(p['amount'], 'KEEL') },
      ]);
    case 'ClaimRewards':
      return view('Claim staking rewards', []);
    case 'Unjail':
      return view('Return your jailed validator to the candidate set', []);
    case 'BackObserver':
      return view(p['back'] === false ? 'Stop answering for an observer' : 'Answer for an observer with your bonds: if it is slashed, so are you', [
        { name: 'Observer', field: { k: 'address', value: str(p['observer']) } },
      ]);
    case 'Vote': {
      const choice = str(p['choice']);
      const tone = choice === 'Yes' ? 'good' : choice === 'Abstain' ? 'neutral' : choice === 'Veto' ? 'bad' : 'warn';
      return view(`Vote ${choice.toLowerCase()} on proposal #${amountStr(p['proposal_id'])}`, [
        { name: 'Proposal', field: id('proposal', p['proposal_id']) },
        { name: 'Choice', field: { k: 'badge', value: choice === 'Veto' ? 'No with veto' : choice, tone } },
      ]);
    }
    case 'ExecuteProposal':
      return view(`Execute proposal #${amountStr(p['proposal_id'])}`, [{ name: 'Proposal', field: id('proposal', p['proposal_id']) }]);
    case 'Propose':
      return view(`Propose: ${str(p['title'])}`, [
        { name: 'Title', field: { k: 'text', value: str(p['title']) } },
        { name: 'Description', field: { k: 'text', value: str(p['description']) } },
        { name: 'Kind', field: { k: 'json', value: p['kind'] } },
      ]);
    case 'Attest':
      return view(`Attest tier ${str(p['tier'])}`, [
        { name: 'Subject', field: { k: 'address', value: str(p['subject']) } },
        { name: 'Tier', field: { k: 'number', value: str(p['tier']) } },
        { name: 'Expires', field: { k: 'timestamp', value: Number(p['expires_at']), formatted: formatDate(Number(p['expires_at'])) } },
      ]);
    case 'LockBudget':
      return view(`Lock ${formatAmount(amountStr(p['amount']), 6)} KEEL as action budget`, [{ name: 'Amount', field: amount(p['amount'], 'KEEL') }]);
    case 'UnlockBudget':
      return view(`Unlock ${formatAmount(amountStr(p['amount']), 6)} KEEL of action budget`, [{ name: 'Amount', field: amount(p['amount'], 'KEEL') }]);
    case 'AuthorizeSessionKey': {
      const bits = Number(p['scope'] ?? 0);
      const scopes = scopesFromBits(bits);
      const exp = Number(p['expires_at'] ?? 0);
      return view(sessionSentence(scopes, exp, 'the session key'), [
        { name: 'Session key', field: { k: 'address', value: str(p['key']) } },
        { name: 'Allowed to', field: { k: 'text', value: scopes.length ? scopeWords(scopes) : `nothing (scope ${bits})` } },
        { name: 'Scope bits', field: { k: 'number', value: String(bits) } },
        { name: 'Expires', field: { k: 'timestamp', value: exp, formatted: formatDate(exp) } },
        // Scope 4 is a client's operations key: it moves balances inside that client's custody.
        (bits & 8) !== 0
          ? { name: 'Can move funds', field: { k: 'badge', value: 'Yes, including payouts from your custody', tone: 'bad' } }
          : (bits & 4) !== 0
          ? { name: 'Can move funds', field: { k: 'badge', value: 'Yes, inside your custody', tone: 'warn' } }
          : { name: 'Can move funds', field: { k: 'badge', value: 'Never', tone: 'good' } },
      ]);
    }
    case 'RevokeSessionKey':
      return view('Revoke a session key', [{ name: 'Session key', field: { k: 'address', value: str(p['key']) } }]);
    case 'SetClientFee': {
      const bps = (v: unknown) => `${(Number(v ?? 0) / 100).toFixed(2)}%`;
      return view(`Set retail fees: P2P ${bps(p['p2p_bps'])}, taker ${bps(p['taker_bps'])}, withdraw ${bps(p['withdraw_bps'])}`, [
        { name: 'P2P releases', field: { k: 'text', value: bps(p['p2p_bps']) } },
        { name: 'Order-book fills', field: { k: 'text', value: bps(p['taker_bps']) } },
        { name: 'Withdrawals', field: { k: 'text', value: bps(p['withdraw_bps']) } },
      ]);
    }
    case 'BuyPlan':
      return view(`Buy client plan, tier ${amountStr(p['tier'])}`, [
        { name: 'Tier', field: { k: 'text', value: amountStr(p['tier']) } },
        { name: 'Paid in', field: { k: 'asset', value: 'USDT' } },
      ]);
    case 'SetClientProfile': {
      const fields: NamedField[] = [{ name: 'Name', field: { k: 'text', value: str(p['name']) } }];
      if (str(p['website'])) fields.push({ name: 'Website', field: { k: 'text', value: str(p['website']) } });
      if (str(p['logo'])) fields.push({ name: 'Logo', field: { k: 'text', value: str(p['logo']) } });
      return view(`Set the public profile to ${str(p['name'])}`, fields);
    }
    case 'SetPlanRenewal': {
      const tier = Number(p['tier'] ?? 0);
      return view(tier === 0 ? 'Stop renewing the client plan' : `Renew the client plan at tier ${tier}`, [
        { name: 'Renews at', field: { k: 'text', value: tier === 0 ? 'Does not renew' : `Tier ${tier}` } },
      ]);
    }
    case 'RegisterCustodyVault': {
      const fields: NamedField[] = [
        { name: 'Chain', field: { k: 'text', value: str(p['chain']) } },
        { name: 'Epoch', field: { k: 'number', value: amountStr(p['epoch']) } },
        { name: 'Public key', field: { k: 'hash', value: str(p['public_key']) } },
        { name: 'Signer URL', field: { k: 'text', value: str(p['signer_url']) } },
      ];
      if (present(p['chain_code'])) fields.push({ name: 'Chain code', field: { k: 'hash', value: str(p['chain_code']) } });
      return view(`Register your ${str(p['chain'])} custody vault (epoch ${amountStr(p['epoch'])})`, fields);
    }
    case 'RequestCustodyAddress':
      return view(`Request a ${str(p['chain'])} address in the custody of ${str(p['custodian']).slice(0, 8)}…`, [
        { name: 'Chain', field: { k: 'text', value: str(p['chain']) } },
        { name: 'Custodian', field: { k: 'address', value: str(p['custodian']) } },
      ]);
    case 'RotateCustodyVaults': {
      const raw = typeof action === 'object' && action !== null ? (action as Record<string, unknown>)['RotateCustodyVaults'] : null;
      const list = Array.isArray(raw) ? (raw as Record<string, unknown>[]) : [];
      return view(`Rotate your custody vaults on ${list.length} networks to a fresh key`, [
        { name: 'Networks', field: { k: 'text', value: list.map((r) => str(r['chain'])).join(', ') } },
        { name: 'New signer', field: { k: 'text', value: str(list[0]?.['signer_url']) } },
      ]);
    }
    case 'RegisterCustodyVaults': {
      const raw = typeof action === 'object' && action !== null ? (action as Record<string, unknown>)['RegisterCustodyVaults'] : null;
      const list = Array.isArray(raw) ? (raw as Record<string, unknown>[]) : [];
      return view(`Register your custody vaults on ${list.length} networks`, [
        { name: 'Networks', field: { k: 'text', value: list.map((r) => str(r['chain'])).join(', ') } },
        { name: 'Signer', field: { k: 'text', value: str(list[0]?.['signer_url']) } },
      ]);
    }
    case 'SetCustodyOptions':
      return view(p['hold_deposits'] ? 'Hold deposits to your users until you release them' : 'Credit deposits to your users at once', [
        { name: 'Deposits', field: { k: 'badge', value: p['hold_deposits'] ? 'Held for release' : 'Credited at once', tone: 'neutral' } },
      ]);
    case 'ReleaseCustodyHold': {
      const asset = str(p['asset']);
      const fields: NamedField[] = [
        { name: 'Held for', field: { k: 'address', value: str(p['owner']) } },
        { name: 'Amount', field: amount(p['amount'], asset) },
      ];
      if (present(p['to'])) fields.push({ name: 'Released to', field: { k: 'address', value: str(p['to']) } });
      return view(`Release ${formatAmount(amountStr(p['amount']), decimalsOf(asset))} ${asset} held for ${str(p['owner']).slice(0, 8)}…`, fields);
    }
    case 'WithdrawCustodyFor': {
      const asset = str(p['asset']);
      const paid = present(p['via']) ? str(p['via']) : asset;
      return view(`Pay out ${formatAmount(amountStr(p['amount']), decimalsOf(asset))} ${asset} from the custody of ${str(p['owner']).slice(0, 8)}… to ${str(p['to'])}`, [
        { name: 'From account', field: { k: 'address', value: str(p['owner']) } },
        { name: 'Amount', field: amount(p['amount'], asset) },
        { name: 'Paid out in', field: { k: 'asset', value: paid } },
        { name: 'Destination', field: { k: 'external', chain: paid.split('.')[0] ?? '', value: str(p['to']) } },
        ...(typeof p['fee'] === 'object' && p['fee'] !== null
          ? [{ name: 'Your fee on top', field: amount((p['fee'] as Record<string, unknown>)['amount'], asset) } as NamedField]
          : []),
      ]);
    }
    case 'WithdrawCustodyStable': {
      const via = str(p['via']);
      const chain = via.split('.')[0] ?? '';
      return view(`Withdraw ${formatAmount(amountStr(p['amount']), 6)} USDT from custody as ${via} to ${str(p['to'])}`, [
        { name: 'Amount', field: amount(p['amount'], 'USDT') },
        { name: 'Paid out in', field: { k: 'asset', value: via } },
        { name: 'Destination', field: { k: 'external', chain, value: str(p['to']) } },
      ]);
    }
    case 'WithdrawCustody': {
      const asset = str(p['asset']);
      const chain = asset.split('.')[0] ?? '';
      return view(`Withdraw ${formatAmount(amountStr(p['amount']), decimalsOf(asset))} ${asset} from custody to ${str(p['to'])}`, [
        { name: 'Asset', field: { k: 'asset', value: asset } },
        { name: 'Amount', field: amount(p['amount'], asset) },
        { name: 'Destination', field: { k: 'external', chain, value: str(p['to']) } },
      ]);
    }
    case 'TransferCustody': {
      const legs = Array.isArray(p['legs']) ? (p['legs'] as Record<string, unknown>[]) : [];
      const who = present(p['on_behalf_of']) ? ` for ${str(p['on_behalf_of']).slice(0, 8)}…` : '';
      const fields: NamedField[] = [];
      legs.forEach((l, i) => {
        const n = legs.length > 1 ? ` ${i + 1}` : '';
        if (l['from']) fields.push({ name: `From${n}`, field: { k: 'address', value: str(l['from']) } });
        fields.push({ name: `To${n}`, field: { k: 'address', value: str(l['to']) } });
        fields.push({ name: `Amount${n}`, field: amount(l['amount'], str(l['asset'])) });
      });
      if (present(p['on_behalf_of'])) fields.push({ name: 'On behalf of', field: { k: 'address', value: str(p['on_behalf_of']) } });
      if (present(p['memo'])) fields.push({ name: 'Reference', field: { k: 'text', value: str(p['memo']) } });
      const first = legs[0];
      const summary =
        legs.length === 1 && first
          ? `Transfer ${formatAmount(amountStr(first['amount']), decimalsOf(str(first['asset'])))} ${str(first['asset'])} in custody to ${str(first['to']).slice(0, 8)}…${who}`
          : `Transfer in custody to ${legs.length} accounts${who}`;
      return view(summary, fields);
    }
    case 'SwapCustody': {
      const asset = str(p['asset']);
      const toMarket = str(p['to']) === 'deposit';
      const who = present(p['on_behalf_of']) ? ` for ${str(p['on_behalf_of']).slice(0, 8)}…` : '';
      const fields: NamedField[] = [
        { name: 'Asset', field: { k: 'asset', value: asset } },
        { name: 'Amount', field: amount(p['amount'], asset) },
        { name: 'Direction', field: { k: 'badge', value: toMarket ? 'Into the market' : 'Back into custody', tone: 'neutral' } },
      ];
      if (present(p['on_behalf_of'])) fields.push({ name: 'On behalf of', field: { k: 'address', value: str(p['on_behalf_of']) } });
      return view(
        `${toMarket ? 'Move' : 'Return'} ${formatAmount(amountStr(p['amount']), decimalsOf(asset))} ${asset} ${toMarket ? 'from custody into the market' : 'from the market into custody'}${who}`,
        fields,
      );
    }
    case 'SetOfferArbitrators': {
      const list = Array.isArray(p['arbitrators']) ? (p['arbitrators'] as unknown[]) : [];
      const fields: NamedField[] = [{ name: 'Offer', field: id('offer', p['offer_id']) }];
      list.forEach((a, i) => fields.push({ name: `Arbitrator ${i + 1}`, field: { k: 'address', value: str(a) } }));
      return view(
        list.length ? `Name ${list.length} arbitrator${list.length === 1 ? '' : 's'} on offer #${amountStr(p['offer_id'])}` : `Clear the arbitrators on offer #${amountStr(p['offer_id'])}`,
        fields,
      );
    }
    case 'ChooseArbitrator':
      return view(`Choose the arbitrator for trade #${amountStr(p['trade_id'])}`, [
        { name: 'Trade', field: id('trade', p['trade_id']) },
        { name: 'Arbitrator', field: { k: 'address', value: str(p['arbitrator']) } },
      ]);
    case 'RotateCustodyVault': {
      const fields: NamedField[] = [
        { name: 'Chain', field: { k: 'text', value: str(p['chain']) } },
        { name: 'New public key', field: { k: 'hash', value: str(p['public_key']) } },
        { name: 'Chain code', field: { k: 'hash', value: str(p['chain_code']) } },
        { name: 'New signer URL', field: { k: 'text', value: str(p['signer_url']) } },
      ];
      if (present(p['activate_at'])) fields.push({ name: 'Activate at height', field: { k: 'number', value: amountStr(p['activate_at']) } });
      const when = present(p['activate_at']) ? ` at height ${amountStr(p['activate_at'])}` : ' now';
      return view(`Rotate your ${str(p['chain'])} vault to a fresh key${when}`, fields);
    }
    case 'CancelCustodyRotation':
      return view(`Cancel the pending ${str(p['chain'])} vault rotation`, [{ name: 'Chain', field: { k: 'text', value: str(p['chain']) } }]);
    case 'RetireCustodyGeneration':
      return view(`Retire generation ${amountStr(p['gen'])} of the ${str(p['chain'])} vault`, [
        { name: 'Chain', field: { k: 'text', value: str(p['chain']) } },
        { name: 'Custodian', field: { k: 'address', value: str(p['custodian']) } },
        { name: 'Generation', field: { k: 'number', value: amountStr(p['gen']) } },
      ]);
    default:
      return view(sentence(kind), genericFields(p));
  }
}
