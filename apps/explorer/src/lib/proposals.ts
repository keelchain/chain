/**
 * Every kind of governance proposal as a form: its fields, and how the
 * values typed into them become the `ProposalKind` the chain takes. Pure, so
 * the page only renders fields and the rules are tested here.
 *
 * A kind with a large or binary payload (`ListPair`, the light-client
 * checkpoints) has no field form: "Other (JSON)" takes any ProposalKind as
 * JSON, so nothing the chain accepts is out of reach from the page.
 */

/** `asset` and `module` are picked from a list; `units` is an amount typed in whole units of the asset chosen beside it. */
export type FieldType = 'address' | 'addresses' | 'amount' | 'units' | 'int' | 'text' | 'asset' | 'module' | 'hex' | 'bool' | 'json';

/** What the page knows about the chain when it checks a form: decimals per registered asset, and what the treasury holds. */
export interface ChainContext {
  decimals: Record<string, number>;
  treasury: Record<string, bigint>;
}

/**
 * An amount typed in whole units ("2.5") as smallest units, exactly: no
 * floating point, and no more decimal places than the asset has.
 */
export function toSmallest(text: string, decimals: number): bigint | null {
  const m = /^(\d+)(?:\.(\d+))?$/.exec(text.trim());
  if (!m) return null;
  const frac = m[2] ?? '';
  if (frac.length > decimals) return null;
  return BigInt(m[1]!) * 10n ** BigInt(decimals) + BigInt(frac.padEnd(decimals, '0') || '0');
}

/** Smallest units as whole units, without trailing zeros. */
export function fromSmallest(value: bigint, decimals: number): string {
  const s = value.toString().padStart(decimals + 1, '0');
  const whole = s.slice(0, s.length - decimals);
  const frac = decimals > 0 ? s.slice(-decimals).replace(/0+$/, '') : '';
  return frac ? `${whole}.${frac}` : whole;
}

/**
 * What is wrong with a treasury payment of `text` in `asset`, or null. The
 * same check runs as the amount is typed and again before the wallet opens.
 */
export function spendProblem(asset: string, text: string, ctx: ChainContext): string | null {
  if (!asset) return 'choose the asset first';
  const decimals = ctx.decimals[asset];
  if (decimals === undefined) return `${asset} is not a registered asset`;
  if (text.trim() === '') return 'required';
  if (!/^\d+(\.\d+)?$/.test(text.trim())) return 'a number such as 25 or 2.5';
  const value = toSmallest(text, decimals);
  if (value === null) return `${asset} has ${decimals} decimal places at most`;
  if (value === 0n) return 'must be above zero';
  const held = ctx.treasury[asset] ?? 0n;
  if (value > held) return `the treasury holds ${fromSmallest(held, decimals)} ${asset}`;
  return null;
}

export interface ProposalField {
  name: string;
  label: string;
  type: FieldType;
  hint?: string;
  placeholder?: string;
}

export interface ProposalForm {
  kind: string;
  label: string;
  /** What passing and executing it does, in a sentence. */
  summary: string;
  fields: ProposalField[];
  /** A title for a proposer who leaves it blank. */
  title: (v: Values) => string;
}

export type Values = Record<string, string>;
export type Built = { ok: true; kind: Record<string, unknown> | 'Text' } | { ok: false; error: string };

const ADDRESS = /^[0-9a-f]{64}$/;
/** Modules a `PauseModule` proposal can name: `Action::MODULES` on the chain, without `gov`, which cannot pause itself. */
export const MODULES = [
  'arbitration',
  'attest',
  'budgets',
  'clients',
  'custody',
  'disputes',
  'lightning',
  'liquidity',
  'market_p2p',
  'markets',
  'pools',
  'recovery',
  'sessions',
  'stable',
  'staking',
  'tokens',
  'vaults',
] as const;

export const PROPOSAL_FORMS: ProposalForm[] = [
  {
    kind: 'ParamChange',
    label: 'Change a parameter',
    summary: 'Sets one governance parameter to a new value.',
    fields: [
      { name: 'key', label: 'Parameter', type: 'text', placeholder: 'budget.base' },
      { name: 'value', label: 'New value', type: 'amount', hint: "In the parameter's smallest units." },
    ],
    title: (v) => `Set ${v.key} to ${v.value}`,
  },
  {
    kind: 'TreasurySpend',
    label: 'Spend from the treasury',
    summary: 'Pays an amount of one asset from the treasury to an account.',
    fields: [
      { name: 'to', label: 'Recipient', type: 'address' },
      { name: 'asset', label: 'Asset', type: 'asset' },
      { name: 'amount', label: 'Amount', type: 'units', placeholder: '2.5' },
    ],
    title: (v) => `Pay ${v.amount} ${v.asset} from the treasury`,
  },
  {
    kind: 'SetAttesters',
    label: 'Set the attesters (clients)',
    summary: 'Replaces the whole attester set: the accounts allowed to attest users and run custody vaults.',
    fields: [{ name: 'members', label: 'Attesters', type: 'addresses', hint: 'The complete new set, one address per line. Anyone left out loses the role.' }],
    title: () => 'Set the attesters',
  },
  {
    kind: 'SetArbitrators',
    label: 'Set the arbitrators',
    summary: 'Replaces the governance-elected arbitrator set.',
    fields: [{ name: 'members', label: 'Arbitrators', type: 'addresses', hint: 'The complete new set, one address per line.' }],
    title: () => 'Set the arbitrators',
  },
  {
    kind: 'SetObservers',
    label: 'Set the observers',
    summary: 'Replaces the observer set and the number of them that must agree on a deposit or a payout.',
    fields: [
      { name: 'members', label: 'Observers', type: 'addresses', hint: 'The complete new set, one address per line.' },
      { name: 'threshold', label: 'Threshold', type: 'int', hint: 'How many observers must agree; at least 1 and at most the size of the set.' },
    ],
    title: (v) => `Set the observers (threshold ${v.threshold})`,
  },
  {
    kind: 'BanArbitrator',
    label: 'Ban an arbitrator',
    summary: 'Bars one bonded arbitrator from ruling on disputes.',
    fields: [{ name: 'member', label: 'Arbitrator', type: 'address' }],
    title: (v) => `Ban arbitrator ${String(v.member).slice(0, 8)}…`,
  },
  {
    kind: 'Slash',
    label: 'Slash a bond',
    summary: 'Burns part of every bond an address holds, for a fault the chain cannot prove by itself. A validator is also jailed; an observer or an arbitrator loses its seat.',
    fields: [
      { name: 'who', label: 'Address', type: 'address' },
      { name: 'bps', label: 'Share to burn', type: 'int', hint: 'In hundredths of a percent: 500 is 5%, 10000 is everything.' },
      { name: 'reason', label: 'Reason', type: 'text', placeholder: 'Attested a deposit that never happened' },
    ],
    title: (v) => `Slash ${String(v.who).slice(0, 8)}… by ${Number(v.bps) / 100}%`,
  },
  {
    kind: 'RegisterAsset',
    label: 'Register an asset',
    summary: 'Adds a new asset to the chain.',
    fields: [
      { name: 'asset', label: 'Asset', type: 'text', placeholder: 'ETH.USDC' },
      { name: 'decimals', label: 'Decimals', type: 'int', hint: 'At most 30.' },
    ],
    title: (v) => `Register ${v.asset}`,
  },
  {
    kind: 'SetTokenContract',
    label: 'Set a token contract',
    summary: "Sets the external contract the observers credit as this asset.",
    fields: [
      { name: 'asset', label: 'Asset', type: 'asset' },
      { name: 'contract', label: 'Contract', type: 'hex', hint: 'The 20 bytes of the contract address as 40 hex characters. For a Tron contract, the hex form without its leading 41.' },
    ],
    title: (v) => `Set the contract of ${v.asset}`,
  },
  {
    kind: 'SetStableBasket',
    label: 'Set a stablecoin in the basket',
    summary: 'Adds, caps or disables one network stablecoin as backing of the unified USDT.',
    fields: [
      { name: 'asset', label: 'Asset', type: 'asset' },
      { name: 'cap', label: 'Cap', type: 'amount', hint: 'The most of it the reserve may hold, in smallest units.' },
      { name: 'enabled', label: 'Enabled', type: 'bool' },
    ],
    title: (v) => `${v.enabled === 'true' ? 'Enable' : 'Disable'} ${v.asset} in the stable basket`,
  },
  {
    kind: 'DelistPair',
    label: 'Delist a market',
    summary: 'Removes a trading pair from the order book.',
    fields: [{ name: 'symbol', label: 'Pair', type: 'text', placeholder: 'BTC-USDT' }],
    title: (v) => `Delist ${v.symbol}`,
  },
  {
    kind: 'PauseModule',
    label: 'Pause a module',
    summary: 'Refuses every action of one module until a block height.',
    fields: [
      { name: 'module', label: 'Module', type: 'module' },
      { name: 'until_height', label: 'Until block', type: 'amount' },
    ],
    title: (v) => `Pause ${v.module} until block ${v.until_height}`,
  },
  {
    kind: 'SoftwareUpgrade',
    label: 'Schedule a software upgrade',
    summary: 'Names the version validators must run from a block height.',
    fields: [
      { name: 'version', label: 'Version', type: 'text', placeholder: '0.3.0' },
      { name: 'height', label: 'At block', type: 'amount', hint: 'Must be above the current height.' },
    ],
    title: (v) => `Upgrade to ${v.version} at block ${v.height}`,
  },
  {
    kind: 'Text',
    label: 'Text only (a signal vote)',
    summary: 'Changes nothing on the chain when it passes: the title and description are what is voted on.',
    fields: [],
    title: () => '',
  },
  {
    kind: 'Json',
    label: 'Other (JSON)',
    summary: 'Any proposal kind, as the JSON the chain takes. For ListPair and the light-client checkpoints, which have no form here.',
    fields: [{ name: 'json', label: 'ProposalKind', type: 'json', placeholder: '{"ListPair":{…}}' }],
    title: (v) => {
      try {
        return `Proposal: ${Object.keys(JSON.parse(v.json ?? '{}') as object)[0] ?? 'custom'}`;
      } catch {
        return 'Proposal';
      }
    },
  },
];

export function formFor(kind: string): ProposalForm {
  const form = PROPOSAL_FORMS.find((f) => f.kind === kind);
  if (!form) throw new Error(`unknown proposal kind ${kind}`);
  return form;
}

type Parsed = { ok: true; value: unknown } | { ok: false; error: string };

function parseField(field: ProposalField, raw: string | undefined): Parsed {
  const s = (raw ?? '').trim();
  const bad = (why: string): Parsed => ({ ok: false, error: `${field.label}: ${why}` });
  switch (field.type) {
    case 'address': {
      const a = s.toLowerCase();
      return ADDRESS.test(a) ? { ok: true, value: a } : bad('an address is 64 hex characters');
    }
    case 'addresses': {
      const list = s.split(/[\s,]+/).map((a) => a.toLowerCase()).filter((a) => a.length > 0);
      if (list.length === 0) return bad('at least one address');
      const wrong = list.find((a) => !ADDRESS.test(a));
      if (wrong) return bad(`"${wrong.slice(0, 12)}…" is not an address (64 hex characters)`);
      if (new Set(list).size !== list.length) return bad('an address is listed twice');
      return { ok: true, value: list };
    }
    case 'amount':
      return /^\d+$/.test(s) ? { ok: true, value: BigInt(s) } : bad('a whole number in smallest units');
    case 'int':
      return /^\d+$/.test(s) && Number(s) <= 0xffffffff ? { ok: true, value: Number(s) } : bad('a whole number');
    case 'asset':
      return s.length > 0 ? { ok: true, value: s } : bad('choose one');
    case 'module':
      return (MODULES as readonly string[]).includes(s) ? { ok: true, value: s } : bad('choose one');
    case 'units':
      // Converted in buildKind, which knows the asset beside it.
      return { ok: true, value: s };
    case 'text':
      return s.length > 0 ? { ok: true, value: s } : bad('required');
    case 'hex': {
      const h = s.replace(/^0x/i, '').toLowerCase();
      return h.length > 0 && h.length % 2 === 0 && /^[0-9a-f]+$/.test(h) ? { ok: true, value: h } : bad('hex bytes');
    }
    case 'bool':
      return { ok: true, value: s === 'true' };
    case 'json':
      try {
        const v = JSON.parse(s) as unknown;
        if (!v || typeof v !== 'object' || Array.isArray(v) || Object.keys(v).length !== 1) {
          return bad('one object with a single key naming the kind, e.g. {"DelistPair":{"symbol":"BTC-USDT"}}');
        }
        return { ok: true, value: v };
      } catch {
        return bad('not valid JSON');
      }
  }
}

/** The `ProposalKind` for what was typed, or the first thing wrong with it. */
const NO_CONTEXT: ChainContext = { decimals: {}, treasury: {} };

export function buildKind(kind: string, values: Values, ctx: ChainContext = NO_CONTEXT): Built {
  const form = formFor(kind);
  const out: Record<string, unknown> = {};
  for (const field of form.fields) {
    const parsed = parseField(field, values[field.name]);
    if (!parsed.ok) return { ok: false, error: parsed.error };
    out[field.name] = parsed.value;
  }
  if (kind === 'Json') return { ok: true, kind: out.json as Record<string, unknown> };
  // A unit variant: the chain takes the bare name, not an object.
  if (kind === 'Text') return { ok: true, kind: 'Text' };
  if (kind === 'SetTokenContract' && (out.contract as string).length !== 40) return { ok: false, error: 'Contract: 20 bytes, which is 40 hex characters' };
  if (kind === 'TreasurySpend') {
    const asset = out.asset as string;
    const problem = spendProblem(asset, out.amount as string, ctx);
    if (problem) return { ok: false, error: `Amount: ${problem}` };
    out.amount = toSmallest(out.amount as string, ctx.decimals[asset]!);
  }
  for (const field of form.fields) {
    if (field.type === 'asset' && Object.keys(ctx.decimals).length > 0 && ctx.decimals[out[field.name] as string] === undefined) {
      return { ok: false, error: `${field.label}: ${String(out[field.name])} is not a registered asset` };
    }
  }
  if (kind === 'RegisterAsset' && (out.decimals as number) > 30) return { ok: false, error: 'Decimals: at most 30' };
  if (kind === 'SetObservers') {
    const n = (out.members as string[]).length;
    const t = out.threshold as number;
    if (t < 1 || t > n) return { ok: false, error: `Threshold: between 1 and ${n}, the size of the set` };
  }
  return { ok: true, kind: { [kind]: out } };
}
