/**
 * Lightning in the wallet: reading what a BOLT11 invoice asks for, and the
 * observer's invoice API a deposit is requested from. A Lightning deposit
 * pays an invoice issued by an observer's node whose description names the
 * Keel account; a Lightning withdrawal is an ordinary `Withdraw` of BTC.BTC
 * whose destination is an invoice.
 */

/** The human-readable prefixes of BOLT11, by Bitcoin network. */
const PREFIXES = ['lnbcrt', 'lntbs', 'lntb', 'lnbc'] as const;
type Prefix = (typeof PREFIXES)[number];
/** Which Bitcoin network an invoice prefix belongs to. */
const BITCOIN_NETWORK: Record<Prefix, string> = { lnbc: 'mainnet', lntb: 'testnet', lntbs: 'signet', lnbcrt: 'regtest' };

export interface InvoiceInfo {
  /** Bitcoin network the invoice is on: mainnet, testnet, signet or regtest. */
  bitcoinNetwork: string;
  /** The amount in sats, or null for an invoice that names none. */
  sats: bigint | null;
}

/**
 * What an invoice asks for, from its readable part alone, or null when the
 * text is not a BOLT11 invoice. The amount is the digits after the prefix
 * with a multiplier: m, u, n or p of a bitcoin.
 */
export function readInvoice(text: string): InvoiceInfo | null {
  const s = text.trim().toLowerCase().replace(/^lightning:/, '');
  // The readable part ends at the last "1"; what follows is the data.
  const split = s.lastIndexOf('1');
  if (split < 4 || !/^[02-9ac-hj-np-z]+$/.test(s.slice(split + 1)) || s.length - split < 100) return null;
  const hrp = s.slice(0, split);
  const prefix = PREFIXES.find((p) => hrp.startsWith(p));
  if (!prefix) return null;
  const rest = hrp.slice(prefix.length);
  if (rest === '') return { bitcoinNetwork: BITCOIN_NETWORK[prefix], sats: null };
  const m = /^(\d+)([munp]?)$/.exec(rest);
  if (!m) return null;
  const n = BigInt(m[1]!);
  // In pico-bitcoin, then to sats (1 sat = 10,000 pBTC). A fraction of a sat is not payable here.
  const pico = m[2] === 'm' ? n * 1_000_000_000n : m[2] === 'u' ? n * 1_000_000n : m[2] === 'n' ? n * 1_000n : m[2] === 'p' ? n : n * 1_000_000_000_000n;
  if (pico % 10_000n !== 0n) return null;
  return { bitcoinNetwork: BITCOIN_NETWORK[prefix], sats: pico / 10_000n };
}

/** The routing allowance the chain locks on top of a Lightning withdrawal; what is unspent comes back. */
export function routingAllowance(sats: bigint, maxFeeBps: number, minFeeSats: number): bigint {
  const share = (sats * BigInt(maxFeeBps)) / 10_000n;
  return share > BigInt(minFeeSats) ? share : BigInt(minFeeSats);
}

/** What the observer's invoice API says before an invoice is asked for. */
export interface LightningInfo {
  /** The most one deposit may be right now, in sats; null when the node sets no limit. */
  maxDepositSat: number | null;
  /** Why no deposit can be taken, when none can. */
  unavailable: string | null;
  invoiceExpirySecs: number;
}

export async function fetchLightningInfo(base: string): Promise<LightningInfo> {
  const res = await fetch(`${base.replace(/\/$/, '')}/v1/lightning/info`);
  if (!res.ok) throw new Error(`Lightning is not available on this network (${res.status}).`);
  const j = (await res.json()) as { max_deposit_sat?: number | null; unavailable?: string | null; invoice_expiry_secs?: number };
  return { maxDepositSat: j.max_deposit_sat ?? null, unavailable: j.unavailable ?? null, invoiceExpirySecs: Number(j.invoice_expiry_secs ?? 3600) };
}

export interface DepositInvoice {
  paymentRequest: string;
  expiresAt: number;
}

/** Asks for an invoice that credits `owner` with `sats` once it is paid. */
export async function requestDepositInvoice(base: string, owner: string, sats: bigint): Promise<DepositInvoice> {
  const res = await fetch(`${base.replace(/\/$/, '')}/v1/lightning/invoice`, {
    method: 'POST',
    headers: { 'content-type': 'application/json' },
    body: JSON.stringify({ owner, amount_sat: Number(sats) }),
  });
  const j = (await res.json().catch(() => ({}))) as { payment_request?: string; expires_at?: number; error?: string };
  if (!res.ok || !j.payment_request) throw new Error(j.error ? j.error.charAt(0).toUpperCase() + j.error.slice(1) : `The invoice was refused (${res.status}).`);
  // The invoice must ask for exactly what was requested: anything else is not paid.
  const read = readInvoice(j.payment_request);
  if (!read || read.sats !== sats) throw new Error('The node answered with an invoice for a different amount; it was discarded.');
  return { paymentRequest: j.payment_request, expiresAt: Number(j.expires_at ?? 0) };
}
