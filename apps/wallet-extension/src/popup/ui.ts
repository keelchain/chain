/** Popup ↔ background client. */
import { fromWire, toWire, type RuntimeUiMessage } from '../core/protocol';
import type { UiState } from '../background/wallet';
import type { ChainDepositRow } from '@keelchain/sdk';
import { NO_CAPACITY, parseCapacity, type Capacity } from '../core/capacity';

export type { UiState };

export async function call<T = unknown>(method: string, params: unknown = {}): Promise<T> {
  const msg: RuntimeUiMessage = { kind: 'keel:ui', method, params: toWire(params) };
  let res: { ok: true; result: unknown } | { ok: false; error: string } | undefined;
  try {
    res = (await chrome.runtime.sendMessage(msg)) as typeof res;
  } catch (e) {
    throw new Error(noBackgroundMessage(e));
  }
  if (!res) throw new Error('The wallet background is not responding.');
  if (!res.ok) throw new Error(res.error);
  return fromWire(res.result) as T;
}

/**
 * Why the popup cannot reach the wallet's background, in words. The usual
 * cause is the package built for the other browser family: the Firefox
 * build has no service worker, which a Chromium browser needs, and the
 * Chromium build has no background script, which Firefox needs.
 */
export function noBackgroundMessage(e: unknown, isFirefox: boolean = typeof navigator !== 'undefined' && /firefox/i.test(navigator.userAgent)): string {
  const raw = e instanceof Error ? e.message : String(e);
  if (!/receiving end does not exist|could not establish connection/i.test(raw)) return raw;
  let bg: { service_worker?: string; scripts?: string[] } = {};
  try {
    bg = (chrome.runtime.getManifest() as { background?: typeof bg }).background ?? {};
  } catch {
    // no manifest to read: fall through to the general advice
  }
  if (!isFirefox && !bg.service_worker) {
    return 'This is the Firefox package, and this browser is not Firefox, so the wallet cannot start. Remove it, download the Chromium package (Chrome, Brave, Edge, Opera) from keelchain.com/wallet, and load that one.';
  }
  if (isFirefox && !bg.scripts) {
    return 'This is the Chromium package, and this browser is Firefox, so the wallet cannot start. Remove it, download the Firefox package from keelchain.com/wallet, and load that one.';
  }
  return 'The wallet could not start in this browser. Reload the extension from the browser\'s extensions page; if that does not help, remove it and install the package for your browser from keelchain.com/wallet.';
}

export const getState = () => call<UiState>('getState');

export interface Balance {
  asset: string;
  account_type: string;
  balance: string | number;
}

export interface AccountResponse {
  nonce: number;
  balances: Balance[];
  tier?: number;
  /** Action capacity from the payload's `budget`; absent when the node sent none. */
  capacity?: Capacity;
}

/** The account's deposit address on one chain, or null when none was assigned yet. */
export async function fetchDepositAddress(rpc: string, address: string, chain: string): Promise<{ index: number; address: string } | null> {
  const res = await fetch(`${rpc.replace(/\/$/, '')}/v1/vaults/${chain}/addresses?owner=${address}`);
  if (!res.ok) return null;
  const j = (await res.json()) as { addresses?: { index: number; address: string | null }[] };
  const row = j.addresses?.[0];
  return row && row.address ? { index: row.index, address: row.address } : null;
}

/** The chain's deposit rows for this owner: pending (observers voting) and credited. */
export async function fetchChainDeposits(rpc: string, address: string): Promise<ChainDepositRow[]> {
  const res = await fetch(`${rpc.replace(/\/$/, '')}/v1/vaults/deposits?owner=${address}`);
  if (!res.ok) return [];
  const j = (await res.json()) as { deposits?: ChainDepositRow[] };
  return Array.isArray(j.deposits) ? j.deposits : [];
}

/** Governance parameters, for the confirmation depth per chain. */
export async function fetchParams(rpc: string): Promise<Record<string, unknown>> {
  const res = await fetch(`${rpc.replace(/\/$/, '')}/v1/params`);
  if (!res.ok) return {};
  const j = (await res.json()) as Record<string, unknown>;
  return typeof j === 'object' && j !== null ? j : {};
}

/** GET <rpc>/v1/accounts/<addr>; an unknown account (404) is an empty one. */
export async function fetchAccount(rpc: string, address: string): Promise<AccountResponse> {
  const res = await fetch(`${rpc.replace(/\/$/, '')}/v1/accounts/${address}`);
  if (res.status === 404) return { nonce: 0, balances: [], capacity: NO_CAPACITY };
  if (!res.ok) throw new Error(`RPC ${res.status}`);
  const j = (await res.json()) as Partial<AccountResponse>;
  const capacity = parseCapacity(j);
  return { nonce: Number(j.nonce ?? 0), balances: Array.isArray(j.balances) ? j.balances : [], ...(j.tier !== undefined ? { tier: j.tier } : {}), ...(capacity ? { capacity } : {}) };
}

/** The limits in force for Lightning withdrawals, from the node's `/v1/lightning`. */
export interface LightningLimits {
  enabled: boolean;
  maxWithdrawSats: number;
  maxFeeBps: number;
  minFeeSats: number;
}

export async function fetchLightningLimits(rpc: string): Promise<LightningLimits | null> {
  const res = await fetch(`${rpc.replace(/\/$/, '')}/v1/lightning`);
  if (!res.ok) return null;
  const j = (await res.json()) as { enabled?: boolean; params?: Record<string, unknown> };
  const p = j.params ?? {};
  return { enabled: j.enabled !== false, maxWithdrawSats: Number(p['max_withdraw_sats'] ?? 0), maxFeeBps: Number(p['max_fee_bps'] ?? 0), minFeeSats: Number(p['min_fee_sats'] ?? 0) };
}
