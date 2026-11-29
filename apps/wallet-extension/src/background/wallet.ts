/**
 * The wallet controller: every provider request (from pages) and every UI
 * request (from the popup) ends up here. It has no chrome.* dependency so
 * the whole flow is unit-testable; background/index.ts wires it to the
 * browser.
 */
import { NETWORKS, findNetwork, type Network } from '../core/networks';
import type { KeyValueStore } from '../core/storage';
import { decryptVault, encryptVault, WrongPasswordError } from '../core/vault';
import { accountAddress, generateMnemonic, mnemonicToSeed, normalizeMnemonic, validateMnemonic } from '../core/keys';
import { sessionAction, validateEnvelope, validateSessionRequest } from '../core/actions';
import { decodeAction, sessionSentence, type DecodedAction } from '../core/decode';
import { actionErrorText, lockBudgetAction, NO_CAPACITY_MESSAGE, unlockBudgetAction } from '../core/capacity';
import { signAction, signMessage } from '../core/sign';
import { broadcastBtc, btcFeeRate, btcUtxos, buildBtcTransfer, externalApis, extNetwork, selfKey, tronBalances, tronBroadcast, tronCreateTrc20, tronCreateTrx, tronSign, type ExtNetwork, type SelfChain, type SelfKey } from '../core/selfcustody';
import type { Action } from '../inpage/types';
import { stringifyJson } from '@keelchain/sdk';
import { fromWire, newId, toWire, WalletError, type ProviderEvent, type ProviderRequest } from '../core/protocol';
import type { AccountInfo, Envelope, SessionScope } from '../inpage/types';
import { Approvals, type ApprovalRequest, type NetworkRef } from './approvals';
import { Session } from './session';
import { loadState, saveState, type AccountMeta, type WalletState } from './state';

/** External chains a wallet account can receive on: RPC path, action enum name, label. */
/** Accounts one wallet lists, and the length of an account's name. */
const MAX_ACCOUNTS = 10;
const MAX_ACCOUNT_NAME = 24;

const DEPOSIT_CHAINS: Record<string, { path: string; action: string; label: string }> = {
  BTC: { path: 'BTC', action: 'Bitcoin', label: 'Bitcoin' },
  ETH: { path: 'ETH', action: 'Ethereum', label: 'Ethereum' },
  TRON: { path: 'TRON', action: 'Tron', label: 'Tron' },
  // The same address as Ethereum: the chain shares the key path between the two.
  BSC: { path: 'BSC', action: 'Bsc', label: 'BNB Smart Chain' },
  SOL: { path: 'SOL', action: 'Solana', label: 'Solana' },
};

export interface SelfAddresses {
  supported: boolean;
  network: ExtNetwork | null;
  addresses: Partial<Record<SelfChain, { address: string; path: string }>>;
}

export interface SelfBalances {
  supported: boolean;
  balances: { chain: SelfChain; asset: string; amount: string; pending: string }[];
  unreachable: string[];
}

export interface RecoveryRow {
  id: number;
  chain: string;
  evm_chain_id?: number | null;
  token?: string | null;
  to: string;
  status: string;
  amount: string;
  tx_hash?: string | null;
  external_tx?: string | null;
  created_height: number;
}

export interface DepositAddressInfo {
  chain: string;
  label: string;
  index: number;
  address: string;
  /** true when this call assigned the address. */
  fresh: boolean;
  /** The client whose custody vault the address belongs to; null for the network vault. */
  custodian: string | null;
}


export interface WalletDeps {
  store: KeyValueStore;
  session: Session;
  approvals: Approvals;
  /** Deliver an event to one origin (or to every page when `origin` is null). */
  emit: (origin: string | null, event: ProviderEvent) => void;
  now?: () => number;
}

/** What the popup renders from. */
export interface UiState {
  hasVault: boolean;
  locked: boolean;
  remainingMs: number;
  network: Network;
  networks: readonly Network[];
  accounts: AccountMeta[];
  activeIndex: number;
  address: string | null;
  /** Origins connected on the current network. */
  connectedOrigins: string[];
  settings: WalletState['settings'];
  pending: ApprovalRequest[];
}

/** A node refusal as a message the popup can show. `NOT_ACTIVATED` gets the
 *  remedy spelled out: the address needs the activation dust first
 *  (docs/governance.md, `budget.activation_keel`). */
function refusal(what: 'action' | 'request', outcome: { code?: unknown; error?: unknown }, status: number): UiError {
  if (outcome.code === 'NOT_ACTIVATED') {
    const m = /floor of (\d+)/.exec(String(outcome.error ?? ''));
    const keel = m ? (Number(m[1]) / 1_000_000).toString() : 'a small amount of';
    return new UiError(`This address holds no KEEL yet. It needs at least ${keel} KEEL before the chain accepts anything from it: use the faucet, or receive a transfer, then try again.`);
  }
  if (outcome.code === 'BUDGET_EXHAUSTED') return new UiError(NO_CAPACITY_MESSAGE);
  return new UiError(`The node refused the ${what}: ${JSON.stringify(outcome.error ?? status)}`);
}

export class UiError extends Error {
  constructor(message: string) {
    super(message);
    this.name = 'UiError';
  }
}

function assertOrigin(origin: string): void {
  let u: URL;
  try {
    u = new URL(origin);
  } catch {
    throw new WalletError('INVALID_REQUEST', 'Bad origin');
  }
  if (u.origin !== origin || !/^https?:$/.test(u.protocol)) throw new WalletError('INVALID_REQUEST', 'Bad origin');
}

function rec(v: unknown): Record<string, unknown> {
  return typeof v === 'object' && v !== null ? (v as Record<string, unknown>) : {};
}

export class Wallet {
  private state: WalletState | null = null;
  private readonly now: () => number;

  constructor(private readonly deps: WalletDeps) {
    this.now = deps.now ?? (() => Date.now());
  }

  private async st(): Promise<WalletState> {
    if (!this.state) this.state = await loadState(this.deps.store);
    return this.state;
  }

  private async save(): Promise<void> {
    if (this.state) await saveState(this.deps.store, this.state);
  }

  private allNetworks(s: WalletState): Network[] {
    return [...NETWORKS, ...s.customNetworks];
  }

  private network(s: WalletState): Network {
    return this.allNetworks(s).find((n) => n.id === s.networkId) ?? findNetwork(s.networkId) ?? NETWORKS[0]!;
  }

  private networkRef(n: Network): NetworkRef {
    return { id: n.id, name: n.name, chainId: n.chainId };
  }

  private activeAccount(s: WalletState): AccountMeta {
    const a = s.accounts.find((x) => x.index === s.activeIndex) ?? s.accounts[0];
    if (!s.vault || !a) throw new WalletError('NO_ACCOUNT', 'Create or import a wallet first.');
    return a;
  }

  private info(s: WalletState): AccountInfo {
    const n = this.network(s);
    return { address: this.activeAccount(s).address, network: n.id, chainId: n.chainId };
  }

  private isConnected(s: WalletState, origin: string, networkId = s.networkId): boolean {
    return Boolean(s.connections[networkId]?.[origin]);
  }

  private requireSigningNetwork(s: WalletState): Network {
    const n = this.network(s);
    if (n.placeholder) throw new WalletError('WRONG_NETWORK', `${n.name} cannot sign yet. Switch the wallet to another network.`);
    return n;
  }

  private async approve(req: ApprovalRequest): Promise<void> {
    await this.deps.approvals.ask(req);
    this.deps.session.touch();
  }

  private requireKey(index: number) {
    const k = this.deps.session.keypair(index);
    if (!k) throw new WalletError('LOCKED');
    return k;
  }

  // ------------------------------------------------------------------ provider (pages)

  /** Handles one page request; params and result are wire JSON (bigint markers). */
  async handleProvider(origin: string, request: ProviderRequest): Promise<unknown> {
    assertOrigin(origin);
    const params = fromWire(request.params);
    switch (request.method) {
      case 'connect':
        return toWire(await this.connect(origin, params));
      case 'disconnect':
        await this.disconnect(origin);
        return null;
      case 'getAccount':
        return toWire(await this.getAccount(origin));
      case 'signMessage':
        return toWire(await this.signMessage(origin, params));
      case 'signAction':
        return toWire(await this.signAction(origin, params));
      case 'authorizeSession':
        return toWire(await this.authorizeSession(origin, params));
      default:
        throw new WalletError('INVALID_REQUEST', `Unknown method ${String(request.method)}`);
    }
  }

  async connect(origin: string, opts: unknown): Promise<AccountInfo> {
    const s = await this.st();
    const wanted = rec(opts)['network'];
    if (wanted !== undefined) {
      if (typeof wanted !== 'string' || !findNetwork(wanted)) throw new WalletError('INVALID_REQUEST', `Unknown network ${String(wanted)}`);
      if (wanted !== s.networkId) throw new WalletError('WRONG_NETWORK', `The wallet is on ${s.networkId}, the site wants ${wanted}. Switch the network in the wallet.`);
    }
    const account = this.activeAccount(s);
    const n = this.network(s);
    if (this.isConnected(s, origin)) return this.info(s);
    await this.approve({ id: newId('apr'), kind: 'connect', origin, address: account.address, network: this.networkRef(n), createdAt: this.now() });
    const byNet = (s.connections[n.id] ??= {});
    byNet[origin] = { connectedAt: this.now() };
    await this.save();
    return this.info(s);
  }

  async disconnect(origin: string): Promise<void> {
    const s = await this.st();
    if (!this.isConnected(s, origin)) return;
    delete s.connections[s.networkId]?.[origin];
    await this.save();
    this.deps.emit(origin, { event: 'disconnect', payload: { network: s.networkId } });
  }

  async getAccount(origin: string): Promise<AccountInfo | null> {
    const s = await this.st();
    if (!s.vault || s.accounts.length === 0 || !this.isConnected(s, origin)) return null;
    return this.info(s);
  }

  private async requireConnected(origin: string): Promise<{ s: WalletState; account: AccountMeta; network: Network }> {
    const s = await this.st();
    const account = this.activeAccount(s);
    if (!this.isConnected(s, origin)) throw new WalletError('NOT_CONNECTED');
    const network = this.requireSigningNetwork(s);
    return { s, account, network };
  }

  async signMessage(origin: string, params: unknown): Promise<{ address: string; signature: string }> {
    const message = typeof params === 'string' ? params : rec(params)['message'];
    if (typeof message !== 'string' || message.length === 0) throw new WalletError('INVALID_REQUEST', 'message must be a non-empty string');
    if (message.length > 16_384) throw new WalletError('INVALID_REQUEST', 'message too long');
    const { account, network } = await this.requireConnected(origin);
    await this.approve({ id: newId('apr'), kind: 'signMessage', origin, address: account.address, network: this.networkRef(network), createdAt: this.now(), message });
    const key = this.requireKey(account.index);
    return { address: account.address, signature: signMessage(key, message) };
  }

  private checkEnvelope(envelope: Envelope, account: AccountMeta, network: Network): void {
    if (envelope.chain_id !== network.chainId) throw new WalletError('WRONG_NETWORK', `Action is for chain id ${envelope.chain_id}; the wallet is on ${network.name} (chain id ${network.chainId}).`);
    if (envelope.signer !== account.address) throw new WalletError('INVALID_REQUEST', 'envelope.signer must equal the connected address');
  }

  async signAction(origin: string, params: unknown) {
    const p = rec(params);
    const envelope = validateEnvelope(p['envelope']);
    const { account, network } = await this.requireConnected(origin);
    this.checkEnvelope(envelope, account, network);
    const decoded: DecodedAction = decodeAction(envelope.action);
    const ctxRaw = rec(p['context']);
    const context = { title: typeof ctxRaw['title'] === 'string' ? ctxRaw['title'] : undefined, description: typeof ctxRaw['description'] === 'string' ? ctxRaw['description'] : undefined };
    const req: ApprovalRequest = { id: newId('apr'), kind: 'signAction', origin, address: account.address, network: this.networkRef(network), createdAt: this.now(), envelope, decoded };
    if (context.title !== undefined || context.description !== undefined) req.context = context;
    await this.approve(req);
    const key = this.requireKey(account.index);
    return signAction(key, envelope.nonce, envelope.chain_id, envelope.action);
  }

  async authorizeSession(origin: string, params: unknown) {
    const sreq = validateSessionRequest(params, Math.floor(this.now() / 1000));
    const { account, network } = await this.requireConnected(origin);
    const action = sessionAction(sreq);
    const envelope = validateEnvelope({ signer: account.address, nonce: sreq.nonce, chain_id: sreq.chain_id, action });
    this.checkEnvelope(envelope, account, network);
    const scope: SessionScope[] = sreq.scope;
    await this.approve({
      id: newId('apr'), kind: 'authorizeSession', origin, address: account.address, network: this.networkRef(network), createdAt: this.now(),
      envelope, decoded: decodeAction(action), sentence: sessionSentence(scope, sreq.expires_at, origin), scope, expires_at: sreq.expires_at, key: sreq.key,
    });
    const key = this.requireKey(account.index);
    return signAction(key, envelope.nonce, envelope.chain_id, envelope.action);
  }

  // ------------------------------------------------------------------ UI (popup)

  async uiState(): Promise<UiState> {
    const s = await this.st();
    const n = this.network(s);
    const active = s.accounts.find((a) => a.index === s.activeIndex) ?? s.accounts[0] ?? null;
    return {
      hasVault: s.vault !== null,
      locked: !this.deps.session.unlocked,
      remainingMs: this.deps.session.remainingMs,
      network: n,
      networks: this.allNetworks(s),
      accounts: s.accounts,
      activeIndex: active?.index ?? 0,
      address: active?.address ?? null,
      connectedOrigins: Object.keys(s.connections[n.id] ?? {}),
      settings: s.settings,
      pending: this.deps.approvals.list(),
    };
  }

  /** Popup requests. Errors are surfaced as `UiError` messages. */
  async handleUi(method: string, params: unknown): Promise<unknown> {
    const p = rec(fromWire(params));
    switch (method) {
      case 'ping':
        return { ok: true, unlocked: this.deps.session.unlocked };
      case 'getState':
        return this.uiState();
      case 'generateMnemonic':
        return { mnemonic: generateMnemonic() };
      case 'validateMnemonic':
        return { valid: typeof p['mnemonic'] === 'string' && validateMnemonic(p['mnemonic']) };
      case 'createVault':
        return this.createVault(String(p['mnemonic'] ?? ''), String(p['password'] ?? ''));
      case 'unlock':
        return this.unlock(String(p['password'] ?? ''));
      case 'lock':
        // The popup renders whatever this returns, so hand back the state.
        this.deps.session.lock();
        return this.uiState();
      case 'touch':
        this.deps.session.touch();
        return { ok: true };
      case 'addAccount':
        return this.addAccount(typeof p['name'] === 'string' ? p['name'] : undefined);
      case 'removeAccount':
        return this.removeAccount(Number(p['index']));
      case 'selectAccount':
        return this.selectAccount(Number(p['index']));
      case 'renameAccount':
        return this.renameAccount(Number(p['index']), String(p['name'] ?? ''));
      case 'switchNetwork':
        return this.switchNetwork(String(p['id'] ?? ''));
      case 'disconnectOrigin':
        return this.disconnectOrigin(String(p['origin'] ?? ''));
      case 'decideApproval':
        return this.decideApproval(String(p['id'] ?? ''), Boolean(p['approved']));
      case 'setAutoLock':
        return this.setAutoLock(Number(p['minutes']));
      case 'setDepositsTo':
        return this.setDepositsTo(String(p['to'] ?? ''));
      case 'selfAddresses':
        return this.selfAddresses();
      case 'selfBalances':
        return this.selfBalances();
      case 'moveToKeel':
        return this.moveToKeel(String(p['chain'] ?? ''), String(p['asset'] ?? ''), String(p['amount'] ?? ''), Boolean(p['max']));
      case 'revealMnemonic':
        return this.revealMnemonic(String(p['password'] ?? ''));
      case 'resetWallet':
        return this.resetWallet(String(p['password'] ?? ''));
      case 'depositAddress':
        return this.depositAddress(String(p['chain'] ?? ''));
      case 'requestRecovery':
        return this.requestRecovery(String(p['chain'] ?? ''), String(p['evmChainId'] ?? ''), String(p['token'] ?? ''), String(p['to'] ?? ''));
      case 'recoveries':
        return this.recoveries();
      case 'send':
        return this.send(String(p['kind'] ?? 'transfer'), String(p['asset'] ?? ''), String(p['to'] ?? ''), String(p['amount'] ?? ''), typeof p['memo'] === 'string' ? p['memo'] : undefined, typeof p['via'] === 'string' ? p['via'] : undefined);
      case 'custodian':
        return this.custodian();
      case 'addNetwork':
        return this.addNetwork(String(p['name'] ?? ''), String(p['rpc'] ?? ''), typeof p['explorer'] === 'string' ? p['explorer'] : '');
      case 'removeNetwork':
        return this.removeNetwork(String(p['id'] ?? ''));
      default:
        throw new UiError(`Unknown UI method ${method}`);
    }
  }

  /**
   * Send from the popup: a `Transfer` (kind `transfer`, to a Keel address)
   * or a `Withdraw` (kind `withdraw`, to an external address on the asset's
   * chain), signed with the active key and posted to the network's RPC.
   * The kinds `lock-budget` and `unlock-budget` move KEEL into and out of
   * the lock that grants action capacity.
   * `amount` is in the asset's smallest units. No site is involved, so the
   * form is the approval; the popup shows the decoded summary first.
   */
  async send(kind: string, asset: string, to: string, amountRaw: string, memo?: string, via?: string): Promise<{ txId: string; ok: boolean; error: string | null }> {
    const s = await this.st();
    const account = this.activeAccount(s);
    const network = this.requireSigningNetwork(s);
    const rpc = network.rpc.replace(/\/$/, '');
    if (!/^\d+$/.test(amountRaw) || BigInt(amountRaw) === 0n) throw new UiError('Enter an amount.');
    const amount = BigInt(amountRaw);
    if (!asset) throw new UiError('Choose an asset.');
    let action: Action;
    if (kind === 'transfer') {
      if (!/^[0-9a-f]{64}$/i.test(to)) throw new UiError('A Keel address is 64 hex characters.');
      action = { Transfer: { to: to.toLowerCase(), asset, amount, memo: memo && memo.length > 0 ? memo : null } } as unknown as Action;
    } else if (kind === 'withdraw' && asset === 'USDT') {
      // One USDT, many networks: the balance is redeemed into the chosen
      // network's USDT and paid out in one action (docs/deposits.md).
      if (!via || !via.includes('.')) throw new UiError('Choose the network to receive your USDT on.');
      if (to.trim().length < 20) throw new UiError('Enter the destination address on the external chain.');
      action = { WithdrawStable: { via, to: to.trim(), amount } } as unknown as Action;
    } else if (kind === 'withdraw-custody' && asset === 'USDT') {
      // The same one USDT in an exchange's custody: redeemed into the
      // chosen network's USDT out of the exchange's own vault.
      if (!via || !via.includes('.')) throw new UiError('Choose the network to receive your USDT on.');
      if (to.trim().length < 20) throw new UiError('Enter the destination address on the external chain.');
      action = { WithdrawCustodyStable: { via, to: to.trim(), amount } } as unknown as Action;
    } else if (kind === 'withdraw' || kind === 'withdraw-custody') {
      if (!asset.includes('.')) throw new UiError(`${asset} is a Keel asset; withdrawals go to an external chain (BTC.BTC, TRON.USDT, …).`);
      if (to.trim().length < 20) throw new UiError('Enter the destination address on the external chain.');
      // A custody balance leaves through the client's own vault and signer.
      action = kind === 'withdraw'
        ? ({ Withdraw: { asset, to: to.trim(), amount } } as unknown as Action)
        : ({ WithdrawCustody: { asset, to: to.trim(), amount } } as unknown as Action);
    } else if (kind === 'swap-to-market' || kind === 'swap-to-custody') {
      // The float swap (docs/models.md): custody <-> the chain's market, no coins moving.
      if (!asset.includes('.') && asset !== 'USDT') throw new UiError(`${asset} is a Keel asset; only bridged assets and USDT sit in custody.`);
      action = { SwapCustody: { asset, amount, to: kind === 'swap-to-market' ? 'deposit' : 'custody', on_behalf_of: null } } as unknown as Action;
    } else if (kind === 'lock-budget' || kind === 'unlock-budget') {
      // Action capacity (core/capacity.ts): KEEL into the lock, or on its way back out.
      if (asset !== 'KEEL') throw new UiError('Action capacity is locked in KEEL.');
      action = kind === 'lock-budget' ? lockBudgetAction(amount) : unlockBudgetAction(amount);
    } else {
      throw new UiError(`Unknown send kind ${kind}`);
    }
    const key = this.requireKey(account.index);
    const acct = await fetch(`${rpc}/v1/accounts/${account.address}`);
    const nonce = acct.status === 404 ? 0 : Number(((await acct.json()) as { nonce?: number }).nonce ?? 0);
    const signed = signAction(key, nonce, network.chainId, action);
    const sub = await fetch(`${rpc}/v1/actions`, { method: 'POST', headers: { 'content-type': 'application/json' }, body: stringifyJson(signed.signed) });
    const outcome = (await sub.json().catch(() => ({}))) as { admitted?: boolean; code?: unknown; error?: unknown; tx_id?: string };
    if (!sub.ok || outcome.admitted === false) throw refusal('action', outcome, sub.status);
    this.deps.session.touch();
    const txId = String(outcome.tx_id ?? signed.tx_id);
    for (let i = 0; i < 40; i++) {
      await new Promise((r) => setTimeout(r, 750));
      const rr = await fetch(`${rpc}/v1/receipts/${txId}`);
      if (rr.ok) {
        const receipt = (await rr.json()) as { ok?: boolean; error?: { code?: string; message?: string } | null };
        return { txId, ok: Boolean(receipt.ok), error: receipt.ok ? null : actionErrorText(receipt.error?.code, receipt.error?.message) };
      }
    }
    return { txId, ok: true, error: 'submitted; the receipt did not arrive in time' };
  }

  /**
   * Ask the observers to move coins that landed at this account's deposit
   * address on a network the chain does not serve, or in a token it does
   * not list, to an address of the user's (`RequestRecovery`). The chain
   * checks the index is the account's; nobody approves anything.
   */
  async requestRecovery(chainArg: string, evmChainIdRaw: string, tokenRaw: string, toRaw: string): Promise<{ txId: string; ok: boolean; error: string | null }> {
    const chain = DEPOSIT_CHAINS[chainArg];
    if (!chain) throw new UiError(`Unknown chain ${chainArg}`);
    if (chainArg === 'BTC') throw new UiError('Nothing can land at a Bitcoin address on another network.');
    const to = toRaw.trim();
    if (to.length < 20) throw new UiError('Enter the destination address on that network.');
    const evmChainId = evmChainIdRaw.trim();
    if (evmChainId && !/^\d+$/.test(evmChainId)) throw new UiError('The EVM chain id is a number (137 for Polygon, 42161 for Arbitrum).');
    if (evmChainId && chainArg !== 'ETH' && chainArg !== 'BSC') throw new UiError('An EVM chain id goes with an EVM address.');
    const token = tokenRaw.trim();
    const s = await this.st();
    const account = this.activeAccount(s);
    const network = this.requireSigningNetwork(s);
    const rpc = network.rpc.replace(/\/$/, '');
    const key = this.requireKey(account.index);
    const acct = await fetch(`${rpc}/v1/accounts/${account.address}`);
    const nonce = acct.status === 404 ? 0 : Number(((await acct.json()) as { nonce?: number }).nonce ?? 0);
    const action = {
      RequestRecovery: {
        chain: chain.action,
        evm_chain_id: evmChainId ? BigInt(evmChainId) : null,
        token: token.length > 0 ? token : null,
        to,
        custodian: null,
        owner: null,
      },
    } as unknown as Action;
    const signed = signAction(key, nonce, network.chainId, action);
    const sub = await fetch(`${rpc}/v1/actions`, { method: 'POST', headers: { 'content-type': 'application/json' }, body: stringifyJson(signed.signed) });
    const outcome = (await sub.json().catch(() => ({}))) as { admitted?: boolean; code?: unknown; error?: unknown; tx_id?: string };
    if (!sub.ok || outcome.admitted === false) throw refusal('request', outcome, sub.status);
    this.deps.session.touch();
    const txId = String(outcome.tx_id ?? signed.tx_id);
    for (let i = 0; i < 40; i++) {
      await new Promise((r) => setTimeout(r, 750));
      const rr = await fetch(`${rpc}/v1/receipts/${txId}`);
      if (rr.ok) {
        const receipt = (await rr.json()) as { ok?: boolean; error?: { code?: string; message?: string } | null };
        return { txId, ok: Boolean(receipt.ok), error: receipt.ok ? null : actionErrorText(receipt.error?.code, receipt.error?.message) };
      }
    }
    return { txId, ok: true, error: 'submitted; the receipt did not arrive in time' };
  }

  /** This account's recovery rows, newest first. */
  async recoveries(): Promise<RecoveryRow[]> {
    const s = await this.st();
    const account = this.activeAccount(s);
    const network = this.requireSigningNetwork(s);
    const rpc = network.rpc.replace(/\/$/, '');
    const res = await fetch(`${rpc}/v1/recovery?owner=${account.address}`);
    if (res.status === 404) return [];
    if (!res.ok) throw new UiError(`RPC ${res.status} listing recoveries`);
    const j = (await res.json()) as { recoveries?: RecoveryRow[] };
    return j.recoveries ?? [];
  }

  /** Add a network the user runs or was given: the chain id comes from its `/v1/status`. */
  async addNetwork(name: string, rpcRaw: string, explorer: string): Promise<UiState> {
    const rpc = rpcRaw.trim().replace(/\/$/, '');
    if (!/^https?:\/\//.test(rpc)) throw new UiError('The RPC URL must start with http:// or https://.');
    if (name.trim().length === 0) throw new UiError('Give the network a name.');
    const res = await fetch(`${rpc}/v1/status`).catch(() => null);
    if (!res || !res.ok) throw new UiError(`Cannot reach ${rpc}/v1/status.`);
    const st = (await res.json()) as { chain_id?: number };
    if (typeof st.chain_id !== 'number') throw new UiError('That RPC did not report a chain id.');
    const s = await this.st();
    const id = `custom-${name.trim().toLowerCase().replace(/[^a-z0-9]+/g, '-')}`;
    if (this.allNetworks(s).some((n) => n.id === id)) throw new UiError('A network with that name exists.');
    s.customNetworks.push({ id, name: name.trim(), rpc, chainId: st.chain_id, explorer: explorer.trim().replace(/\/$/, '') });
    await this.save();
    return this.uiState();
  }

  async removeNetwork(id: string): Promise<UiState> {
    const s = await this.st();
    const n = s.customNetworks.find((x) => x.id === id);
    if (!n) throw new UiError('Not a custom network.');
    s.customNetworks = s.customNetworks.filter((x) => x.id !== id);
    if (s.networkId === id) s.networkId = NETWORKS[0]!.id;
    delete s.connections[id];
    await this.save();
    return this.uiState();
  }

  /**
   * The client whose custody vaults this account's deposits should go to
   * (docs/models.md, Model A): the custodian that already backs a custody
   * balance of the account, else its attester when that client has
   * registered custody vaults. Null for an account of the P2P model, whose
   * coins sit in the network vault.
   */
  async custodian(): Promise<{ custodian: string; chains: string[] } | null> {
    const s = await this.st();
    const account = this.activeAccount(s);
    const network = this.requireSigningNetwork(s);
    const rpc = network.rpc.replace(/\/$/, '');
    const acct = await fetch(`${rpc}/v1/accounts/${account.address}`);
    if (!acct.ok) return null;
    const j = (await acct.json()) as { custodian?: string | null; attester?: string | null };
    const client = j.custodian ?? j.attester ?? null;
    if (!client) return null;
    const res = await fetch(`${rpc}/v1/custody/${client}`);
    if (!res.ok) return null;
    const c = (await res.json()) as { vaults?: { chain: string; status?: string }[] };
    const chains = (c.vaults ?? []).filter((v) => (v.status ?? 'Active') === 'Active').map((v) => v.chain);
    return chains.length > 0 ? { custodian: client, chains } : null;
  }

  /**
   * The active account's deposit address on an external chain: the vault
   * child address the chain assigned to this account. In the custody of a
   * client with a vault on that chain, the address is in the client's
   * vault (`RequestCustodyAddress`); otherwise in the network vault
   * (`RequestDepositAddress`). Assigns one when the account has none yet
   * (a free action; no site is involved, so no approval prompt).
   */
  async depositAddress(chainArg: string): Promise<DepositAddressInfo> {
    const chain = DEPOSIT_CHAINS[chainArg];
    if (!chain) throw new UiError(`Unknown chain ${chainArg}`);
    const s = await this.st();
    const account = this.activeAccount(s);
    const network = this.requireSigningNetwork(s);
    const rpc = network.rpc.replace(/\/$/, '');
    const custody = await this.custodian().catch(() => null);
    const custodian = custody && custody.chains.includes(chain.path) ? custody.custodian : null;
    const find = async (): Promise<DepositAddressInfo | null> => {
      const url = custodian
        ? `${rpc}/v1/custody/${custodian}/${chain.path}/addresses?owner=${account.address}`
        : `${rpc}/v1/vaults/${chain.path}/addresses?owner=${account.address}`;
      const res = await fetch(url);
      if (!res.ok) throw new UiError(`RPC ${res.status} listing ${chain.path} deposit addresses`);
      const j = (await res.json()) as { addresses?: { index: number; address: string | null }[] };
      const row = j.addresses?.[0];
      if (!row) return null;
      if (!row.address) throw new UiError(`${chain.label}: no vault is registered on this network yet.`);
      return { chain: chainArg, label: chain.label, index: row.index, address: row.address, fresh: false, custodian };
    };
    const existing = await find();
    if (existing) return existing;
    const key = this.requireKey(account.index);
    const acct = await fetch(`${rpc}/v1/accounts/${account.address}`);
    const nonce = acct.status === 404 ? 0 : Number(((await acct.json()) as { nonce?: number }).nonce ?? 0);
    const request = custodian
      ? ({ RequestCustodyAddress: { chain: chain.action, custodian } } as unknown as Action)
      : ({ RequestDepositAddress: { chain: chain.action } } as unknown as Action);
    const signed = signAction(key, nonce, network.chainId, request);
    const sub = await fetch(`${rpc}/v1/actions`, { method: 'POST', headers: { 'content-type': 'application/json' }, body: stringifyJson(signed.signed) });
    const outcome = (await sub.json().catch(() => ({}))) as { admitted?: boolean; code?: unknown; error?: unknown };
    if (!sub.ok || outcome.admitted === false) throw refusal('request', outcome, sub.status);
    this.deps.session.touch();
    for (let i = 0; i < 40; i++) {
      await new Promise((r) => setTimeout(r, 750));
      const got = await find();
      if (got) return { ...got, fresh: true };
    }
    throw new UiError('The request was accepted but no address appeared yet; try again in a moment.');
  }

  async createVault(mnemonicRaw: string, password: string): Promise<UiState> {
    const s = await this.st();
    if (s.vault) throw new UiError('A wallet already exists. Reset it first.');
    const mnemonic = normalizeMnemonic(mnemonicRaw);
    if (!validateMnemonic(mnemonic)) throw new UiError('That is not a valid 24-word BIP39 phrase.');
    if (password.length < 8) throw new UiError('Password must be at least 8 characters.');
    const seed = mnemonicToSeed(mnemonic);
    s.vault = await encryptVault({ mnemonic }, password);
    s.accounts = [{ index: 0, address: accountAddress(seed, 0), name: 'Account 1' }];
    s.activeIndex = 0;
    await this.save();
    this.deps.session.unlock(seed, s.settings.autoLockMinutes);
    seed.fill(0);
    return this.uiState();
  }

  async unlock(password: string): Promise<UiState> {
    const s = await this.st();
    if (!s.vault) throw new UiError('No wallet yet.');
    let mnemonic: string;
    try {
      mnemonic = (await decryptVault(s.vault, password)).mnemonic;
    } catch (e) {
      if (e instanceof WrongPasswordError) throw new UiError('Wrong password.');
      throw e;
    }
    const seed = mnemonicToSeed(mnemonic);
    this.deps.session.unlock(seed, s.settings.autoLockMinutes);
    seed.fill(0);
    return this.uiState();
  }

  async addAccount(name?: string): Promise<UiState> {
    const s = await this.st();
    const seed = this.deps.session.currentSeed();
    if (!seed) throw new UiError('Unlock the wallet first.');
    if (s.accounts.length >= MAX_ACCOUNTS) throw new UiError(`A wallet holds at most ${MAX_ACCOUNTS} accounts. Remove one you do not use first.`);
    // The lowest free index, so an account that was removed comes back
    // with the same address when it is added again.
    let index = 0;
    while (s.accounts.some((a) => a.index === index)) index += 1;
    const label = (name ?? '').trim().slice(0, MAX_ACCOUNT_NAME) || `Account ${index + 1}`;
    if (s.accounts.some((a) => a.name === label)) throw new UiError(`There is already an account named "${label}".`);
    s.accounts.push({ index, address: accountAddress(seed, index), name: label });
    s.accounts.sort((a, b) => a.index - b.index);
    // Show the account that was just made: left on the old one, the only
    // trace of the click was a new entry in the account list.
    s.activeIndex = index;
    await this.save();
    this.deps.session.touch();
    const info = this.info(s);
    for (const origin of Object.keys(s.connections[s.networkId] ?? {})) this.deps.emit(origin, { event: 'accountChanged', payload: info });
    return this.uiState();
  }

  async selectAccount(index: number): Promise<UiState> {
    const s = await this.st();
    if (!s.accounts.some((a) => a.index === index)) throw new UiError('No such account.');
    if (s.activeIndex !== index) {
      s.activeIndex = index;
      await this.save();
      const info = this.info(s);
      for (const origin of Object.keys(s.connections[s.networkId] ?? {})) this.deps.emit(origin, { event: 'accountChanged', payload: info });
    }
    return this.uiState();
  }

  async renameAccount(index: number, name: string): Promise<UiState> {
    const s = await this.st();
    const a = s.accounts.find((x) => x.index === index);
    if (!a) throw new UiError('No such account.');
    a.name = name.trim().slice(0, MAX_ACCOUNT_NAME) || a.name;
    await this.save();
    return this.uiState();
  }

  /**
   * Take an account off the wallet's list. Nothing on the chain changes:
   * the address and whatever it holds stay where they are, and adding an
   * account again brings the lowest removed one back, same address. The
   * first account stays, so the wallet always has one.
   */
  async removeAccount(index: number): Promise<UiState> {
    const s = await this.st();
    if (index === 0) throw new UiError('The first account cannot be removed.');
    if (!s.accounts.some((a) => a.index === index)) throw new UiError('No such account.');
    s.accounts = s.accounts.filter((a) => a.index !== index);
    const wasActive = s.activeIndex === index;
    if (wasActive) s.activeIndex = 0;
    await this.save();
    if (wasActive) {
      const info = this.info(s);
      for (const origin of Object.keys(s.connections[s.networkId] ?? {})) this.deps.emit(origin, { event: 'accountChanged', payload: info });
    }
    return this.uiState();
  }

  async switchNetwork(id: string): Promise<UiState> {
    const s = await this.st();
    const n = this.allNetworks(s).find((x) => x.id === id);
    if (!n) throw new UiError('Unknown network.');
    if (n.placeholder) throw new UiError(`${n.name} is not live yet.`);
    if (s.networkId !== n.id) {
      s.networkId = n.id;
      await this.save();
      const origins = new Set<string>();
      for (const byNet of Object.values(s.connections)) for (const o of Object.keys(byNet)) origins.add(o);
      for (const origin of origins) {
        this.deps.emit(origin, { event: 'networkChanged', payload: { network: n.id, chainId: n.chainId } });
        const payload = s.accounts.length > 0 && this.isConnected(s, origin) ? this.info(s) : null;
        this.deps.emit(origin, { event: 'accountChanged', payload });
      }
    }
    return this.uiState();
  }

  async disconnectOrigin(origin: string): Promise<UiState> {
    await this.disconnect(origin);
    return this.uiState();
  }

  async decideApproval(id: string, approved: boolean): Promise<UiState> {
    if (approved && !this.deps.session.unlocked) throw new UiError('Unlock the wallet first.');
    this.deps.approvals.decide(id, approved);
    return this.uiState();
  }

  // ------------------------------------------------------------------ in your wallet (self-custody)

  /** Self-custody is offered on the networks whose external chains the wallet knows the public APIs of. */
  private selfNet(s: WalletState): ExtNetwork | null {
    const n = this.network(s);
    return n.id === 'mainnet' || n.id === 'testnet' ? extNetwork(n.id) : null;
  }

  private selfKeyFor(s: WalletState, chain: SelfChain): SelfKey {
    const net = this.selfNet(s);
    if (!net) throw new UiError('Your own addresses are available on the testnet and mainnet only.');
    const seed = this.deps.session.currentSeed();
    if (!seed) throw new UiError('Unlock the wallet first.');
    return selfKey(seed, chain, this.activeAccount(s).index, net);
  }

  /** The active account's own Bitcoin and Tron addresses, derived from the seed; no secret leaves this method. */
  async selfAddresses(): Promise<SelfAddresses> {
    const s = await this.st();
    const net = this.selfNet(s);
    if (!net) return { supported: false, network: net, addresses: {} };
    const out: SelfAddresses = { supported: true, network: net, addresses: {} };
    for (const chain of ['BTC', 'TRON'] as const) {
      const k = this.selfKeyFor(s, chain);
      out.addresses[chain] = { address: k.address, path: k.path };
      k.privateKey.fill(0);
    }
    return out;
  }

  /** Balances at the own addresses, read from the public chain APIs. Unreachable APIs are reported, not thrown. */
  async selfBalances(): Promise<SelfBalances> {
    const s = await this.st();
    const net = this.selfNet(s);
    if (!net) return { supported: false, balances: [], unreachable: [] };
    const apis = externalApis(net);
    const addrs = await this.selfAddresses();
    const balances: SelfBalances['balances'] = [];
    const unreachable: string[] = [];
    const btcAddr = addrs.addresses.BTC?.address;
    if (btcAddr) {
      try {
        const utxos = await btcUtxos(apis.btc, btcAddr);
        balances.push({ chain: 'BTC', asset: 'BTC.BTC', amount: utxos.reduce((a, u) => a + u.value, 0n).toString(), pending: utxos.filter((u) => !u.confirmed).reduce((a, u) => a + u.value, 0n).toString() });
      } catch {
        unreachable.push(net === 'mainnet' ? 'Bitcoin' : 'Bitcoin signet');
      }
    }
    const tronAddr = addrs.addresses.TRON?.address;
    if (tronAddr) {
      try {
        const b = await tronBalances(apis.tron, tronAddr, apis.usdt);
        balances.push({ chain: 'TRON', asset: 'TRON.TRX', amount: b.trx.toString(), pending: '0' });
        balances.push({ chain: 'TRON', asset: 'TRON.USDT', amount: b.usdt.toString(), pending: '0' });
      } catch {
        unreachable.push(net === 'mainnet' ? 'Tron' : 'Tron Nile');
      }
    }
    return { supported: true, balances, unreachable };
  }

  /**
   * Move coins from the own address into Keel: build, sign and broadcast a
   * transaction to the account's vault deposit address. From there it is an
   * ordinary deposit, which the Deposits card follows. `amount` is in the
   * asset's smallest units; `max` sends everything (Bitcoin: fee taken from
   * the amount; Tron: the TRX fee stays in the wallet, so `max` on TRX keeps
   * a small reserve).
   */
  async moveToKeel(chain: string, asset: string, amountRaw: string, max: boolean): Promise<{ txid: string; amount: string; fee: string; asset: string }> {
    const s = await this.st();
    const net = this.selfNet(s);
    if (!net) throw new UiError('Your own addresses are available on the testnet and mainnet only.');
    if (chain !== 'BTC' && chain !== 'TRON') throw new UiError(`Unknown chain ${chain}`);
    if (!max && (!/^\d+$/.test(amountRaw) || BigInt(amountRaw) === 0n)) throw new UiError('Enter an amount.');
    const apis = externalApis(net);
    const vault = await this.depositAddress(chain);
    const key = this.selfKeyFor(s, chain);
    try {
      if (chain === 'BTC') {
        if (asset !== 'BTC.BTC') throw new UiError('Bitcoin moves BTC.BTC.');
        const utxos = await btcUtxos(apis.btc, key.address);
        const feeRate = await btcFeeRate(apis.btc);
        const built = buildBtcTransfer({ key, utxos, to: vault.address, amount: max ? 0n : BigInt(amountRaw), feeRate, net, sendMax: max });
        const txid = await broadcastBtc(apis.btc, built.hex);
        this.deps.session.touch();
        return { txid, amount: built.amount.toString(), fee: built.fee.toString(), asset };
      }
      const bal = await tronBalances(apis.tron, key.address, apis.usdt);
      if (asset === 'TRON.TRX') {
        // Keep 1.5 TRX for bandwidth when sending everything.
        const amount = max ? bal.trx - 1_500_000n : BigInt(amountRaw);
        if (amount <= 0n || amount > bal.trx) throw new UiError('Not enough TRX.');
        const tx = await tronCreateTrx(apis.tron, key.address, vault.address, amount);
        const txid = await tronBroadcast(apis.tron, tronSign(tx, key.privateKey));
        this.deps.session.touch();
        return { txid, amount: amount.toString(), fee: '0', asset };
      }
      if (asset === 'TRON.USDT') {
        const amount = max ? bal.usdt : BigInt(amountRaw);
        if (amount <= 0n || amount > bal.usdt) throw new UiError('Not enough USDT.');
        if (bal.trx < 1_000_000n) throw new UiError('A USDT transfer needs some TRX in your wallet address for energy; send a few TRX there first.');
        const tx = await tronCreateTrc20(apis.tron, key.address, vault.address, amount, apis.usdt);
        const txid = await tronBroadcast(apis.tron, tronSign(tx, key.privateKey));
        this.deps.session.touch();
        return { txid, amount: amount.toString(), fee: '0', asset };
      }
      throw new UiError(`Tron moves TRON.TRX or TRON.USDT, not ${asset}.`);
    } finally {
      key.privateKey.fill(0);
    }
  }

  async setDepositsTo(to: string): Promise<UiState> {
    if (to !== 'keel' && to !== 'wallet') throw new UiError('Deposits go to "keel" or "wallet".');
    const s = await this.st();
    s.settings.depositsTo = to;
    await this.save();
    return this.uiState();
  }

  async setAutoLock(minutes: number): Promise<UiState> {
    const s = await this.st();
    if (!Number.isFinite(minutes) || minutes < 1 || minutes > 24 * 60) throw new UiError('Auto-lock must be between 1 minute and 24 hours.');
    s.settings.autoLockMinutes = Math.round(minutes);
    await this.save();
    if (this.deps.session.unlocked) this.deps.session.setTtl(s.settings.autoLockMinutes);
    return this.uiState();
  }

  async revealMnemonic(password: string): Promise<{ mnemonic: string }> {
    const s = await this.st();
    if (!s.vault) throw new UiError('No wallet yet.');
    try {
      return { mnemonic: (await decryptVault(s.vault, password)).mnemonic };
    } catch (e) {
      if (e instanceof WrongPasswordError) throw new UiError('Wrong password.');
      throw e;
    }
  }

  async resetWallet(password: string): Promise<UiState> {
    const s = await this.st();
    if (s.vault) {
      try {
        await decryptVault(s.vault, password);
      } catch (e) {
        if (e instanceof WrongPasswordError) throw new UiError('Wrong password.');
        throw e;
      }
    }
    this.deps.approvals.rejectAll('USER_REJECTED');
    this.deps.session.lock();
    const origins = new Set<string>();
    for (const byNet of Object.values(s.connections)) for (const o of Object.keys(byNet)) origins.add(o);
    s.vault = null;
    s.accounts = [];
    s.activeIndex = 0;
    s.connections = {};
    await this.save();
    for (const origin of origins) this.deps.emit(origin, { event: 'disconnect', payload: { network: s.networkId } });
    return this.uiState();
  }
}
