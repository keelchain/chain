import { useQuery, useQueryClient } from '@tanstack/react-query';
import { useState, type FormEvent } from 'react';
import { Link } from 'react-router-dom';
import type { Receipt } from '@keelchain/sdk';
import { useAssets, useParams as useChainParams, useTreasury } from '../api/hooks';
import type { Proposal } from '../api/types';
import { MODULES, PROPOSAL_FORMS, buildKind, formFor, fromSmallest, spendProblem, toSmallest, type ChainContext, type Values } from '../lib/proposals';
import { useHref } from '../network/NetworkContext';
import { useWallet } from '../wallet/WalletContext';
import { Badge, Card } from './ui';

/** Governance is the only way anything on the chain is administered: there
 *  is no admin key. These controls put a proposal of any kind on chain, vote
 *  on an open one and execute a passed one, each signed in Keel Wallet. */
function useGovAction() {
  const w = useWallet();
  const qc = useQueryClient();
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [receipt, setReceipt] = useState<Receipt | null>(null);
  const run = async (action: unknown, title: string) => {
    setBusy(true);
    setError(null);
    try {
      const r = await w.signAndSubmit(action, { title });
      setReceipt(r);
      await qc.invalidateQueries();
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    } finally {
      setBusy(false);
    }
  };
  return { w, run, busy, error, receipt };
}

function ReceiptLine({ r }: { r: Receipt | null }) {
  const href = useHref();
  if (!r) return null;
  return (
    <div className={`receipt ${r.ok ? 'ok' : 'bad'}`} role="status">
      {r.ok ? <Badge tone="good">Applied</Badge> : <Badge tone="bad">Refused</Badge>}{' '}
      <Link to={href(`/tx/${r.tx_id}`)} className="mono small">
        {r.tx_id.slice(0, 16)}…
      </Link>
      {!r.ok && r.error && <span className="small text-2"> {r.error.message}</span>}
    </div>
  );
}

function ConnectPrompt({ what }: { what: string }) {
  const w = useWallet();
  return (
    <div className="row">
      <button type="button" className="btn primary" onClick={() => void w.connect()} disabled={w.busy}>
        {w.busy ? 'Connecting…' : `Connect Keel Wallet to ${what}`}
      </button>
      {w.error && <span className="small down">{w.error}</span>}
    </div>
  );
}

/** What a proposal must clear, from the live parameters. */
function RulesLine({ params }: { params: Record<string, unknown> | undefined }) {
  const p = params ?? {};
  const n = (k: string) => (p[k] === undefined ? null : Number(p[k]));
  const deposit = n('proposal_deposit');
  const period = n('voting_period_blocks');
  const quorum = n('quorum_bps');
  const threshold = n('threshold_bps');
  const timelock = n('timelock_blocks');
  if (deposit === null || period === null || quorum === null || threshold === null) return null;
  return (
    <p className="text-2 small">
      Now in force: a deposit of {(deposit / 1_000_000).toLocaleString('en-US')} KEEL, {period} blocks of voting, {(quorum / 100).toFixed(1)}% of bonded KEEL must vote, and more than {(threshold / 100).toFixed(0)}% of Yes and No must be Yes
      {timelock !== null ? `; ${timelock} blocks after it passes, anyone can execute it.` : '.'}
    </p>
  );
}

/** A new proposal of any kind (lib/proposals.ts), signed in Keel Wallet. */
export function ProposeCard() {
  const { w, run, busy, error, receipt } = useGovAction();
  const params = useChainParams();
  const [kind, setKind] = useState(PROPOSAL_FORMS[0]!.kind);
  const [values, setValues] = useState<Values>({});
  const [title, setTitle] = useState('');
  const [description, setDescription] = useState('');
  const [invalid, setInvalid] = useState<string | null>(null);
  const form = formFor(kind);
  // The read API answers the parameters as dotted keys, which is what `ParamChange` takes.
  const live = params.data?.params as Record<string, unknown> | undefined;
  const keys = Object.keys(live ?? {}).sort();
  const assets = useAssets();
  const treasury = useTreasury();
  const ctx: ChainContext = {
    decimals: Object.fromEntries((assets.data ?? []).map((a) => [a.asset, a.decimals])),
    treasury: Object.fromEntries((treasury.data?.balances.treasury ?? []).map((b) => [b.asset, BigInt(b.balance)])),
  };
  const assetNames = Object.keys(ctx.decimals).sort();
  const paramsHref = useHref()('/governance/params');
  const set = (name: string, value: string) => {
    setValues((v) => ({ ...v, [name]: value }));
    setInvalid(null);
  };
  const submit = (e: FormEvent) => {
    e.preventDefault();
    const built = buildKind(kind, values, ctx);
    if (!built.ok) {
      setInvalid(built.error);
      return;
    }
    const name = title.trim() || form.title(values);
    if (!name) {
      setInvalid('Title: a text proposal is its title and description, so it needs a title');
      return;
    }
    void run({ Propose: { title: name, description: description.trim(), kind: built.kind } }, `Propose: ${name}`);
  };
  return (
    <Card title={<h2>New proposal</h2>}>
      <p className="text-2 small">
        There is no administrative key: parameters, the treasury, the sets of attesters, arbitrators and observers, listings and upgrades all move by vote. A proposal locks the proposal deposit in KEEL (returned unless vetoed), is voted on by bonded KEEL for the voting period, and anyone can execute it after the timelock. The <Link to={paramsHref}>parameters page</Link> shows current values and keelchain.com/docs/governance explains each key.
      </p>
      <RulesLine params={live} />
      {!w.account ? (
        <ConnectPrompt what="propose" />
      ) : (
        <form className="form" onSubmit={submit}>
          <label className="field">
            <span className="field-label">Proposal</span>
            <select
              className="input"
              value={kind}
              onChange={(e) => {
                setKind(e.target.value);
                setValues({});
                setInvalid(null);
              }}
            >
              {PROPOSAL_FORMS.map((f) => (
                <option key={f.kind} value={f.kind}>
                  {f.label}
                </option>
              ))}
            </select>
            <span className="small text-2">{form.summary}</span>
          </label>
          {form.fields.map((f) => {
            const value = values[f.name] ?? '';
            // An amount in whole units is checked as it is typed, against the asset chosen beside it.
            const asset = values['asset'] ?? '';
            const problem = f.type === 'units' && value !== '' ? spendProblem(asset, value, ctx) : null;
            const held = ctx.treasury[asset];
            const decimals = ctx.decimals[asset];
            return (
              <label className="field" key={`${kind}.${f.name}`}>
                <span className="field-label">{f.label}</span>
                {f.type === 'bool' ? (
                  <select className="input" value={values[f.name] ?? 'false'} onChange={(e) => set(f.name, e.target.value)}>
                    <option value="true">Yes</option>
                    <option value="false">No</option>
                  </select>
                ) : f.type === 'asset' || f.type === 'module' ? (
                  <select className="input" value={value} onChange={(e) => set(f.name, e.target.value)} required>
                    <option value="">{f.type === 'asset' ? 'Choose an asset' : 'Choose a module'}</option>
                    {(f.type === 'asset' ? assetNames : [...MODULES]).map((name) => (
                      <option key={name} value={name}>
                        {name}
                      </option>
                    ))}
                  </select>
                ) : f.type === 'addresses' || f.type === 'json' ? (
                  <textarea className="input mono" rows={f.type === 'json' ? 6 : 4} value={value} onChange={(e) => set(f.name, e.target.value)} placeholder={f.placeholder} spellCheck={false} required />
                ) : (
                  <input
                    className={`input${f.type === 'text' ? '' : ' mono'}`}
                    value={value}
                    onChange={(e) => set(f.name, e.target.value)}
                    placeholder={f.placeholder}
                    inputMode={f.type === 'units' ? 'decimal' : f.type === 'amount' || f.type === 'int' ? 'numeric' : undefined}
                    list={kind === 'ParamChange' && f.name === 'key' ? 'param-keys' : undefined}
                    spellCheck={false}
                    aria-invalid={problem !== null}
                    required
                  />
                )}
                {f.type === 'units' &&
                  (problem ? (
                    <span className="small down">{problem.charAt(0).toUpperCase() + problem.slice(1)}.</span>
                  ) : (
                    <span className="small text-2">
                      {asset && decimals !== undefined
                        ? `In ${asset}. The treasury holds ${fromSmallest(held ?? 0n, decimals)} ${asset}.${value ? ` You are proposing ${toSmallest(value, decimals)?.toLocaleString('en-US')} smallest units.` : ''}`
                        : 'Choose the asset first; the amount is typed in whole units, such as 2.5.'}
                    </span>
                  ))}
                {f.hint && <span className="small text-2">{f.hint}</span>}
              </label>
            );
          })}
          <datalist id="param-keys">
            {keys.map((k) => (
              <option key={k} value={k} />
            ))}
          </datalist>
          <label className="field">
            <span className="field-label">Title</span>
            <input className="input" value={title} onChange={(e) => setTitle(e.target.value)} placeholder="Left blank, a title is written from the fields" />
          </label>
          <label className="field">
            <span className="field-label">Description</span>
            <textarea className="input" value={description} onChange={(e) => setDescription(e.target.value)} rows={3} />
          </label>
          <div className="row">
            <button type="submit" className="btn primary" disabled={busy}>
              {busy ? 'Waiting for the wallet…' : 'Propose'}
            </button>
            {(invalid ?? error) && <span className="small down">{invalid ?? error}</span>}
          </div>
          <ReceiptLine r={receipt} />
        </form>
      )}
    </Card>
  );
}

/** KEEL decimals: bonds and balances are in orcas. */
const KEEL = 6;

/** What the connected account can vote with, and what it could bond. */
function useStake() {
  const w = useWallet();
  const address = w.account?.address;
  return useQuery({
    queryKey: ['stake', address],
    enabled: !!address && !!w.rpc,
    refetchInterval: 10_000,
    queryFn: async () => {
      const a = (await w.rpc.account(address!)) as { balances?: { asset: string; account_type: string; balance: string }[] };
      const of = (type: string) => BigInt(a.balances?.find((b) => b.asset === 'KEEL' && b.account_type === type)?.balance ?? '0');
      // A bond sits in the account of its role (`staking::bond_type`); all three vote.
      return { bonded: of('stake_bond') + of('observer_bond') + of('arbitrator_bond'), arbitrator: of('arbitrator_bond'), spendable: of('deposit') };
    },
  });
}

/** What is wrong with bonding `text` KEEL, or null. */
export function bondProblem(text: string, bonded: bigint, spendable: bigint, min: bigint): string | null {
  if (text.trim() === '') return null;
  if (!/^\d+(\.\d+)?$/.test(text.trim())) return 'A number of KEEL, such as 50000.';
  const value = toSmallest(text, KEEL);
  if (value === null) return 'KEEL has 6 decimal places at most.';
  if (value === 0n) return 'Must be above zero.';
  if (value > spendable) return `You have ${fromSmallest(spendable, KEEL)} KEEL available.`;
  if (bonded + value < min) return `A bond is at least ${fromSmallest(min, KEEL)} KEEL.`;
  return null;
}

/**
 * Voting weight is bonded KEEL, and the bond open to any holder is the
 * arbitrator's. KEEL that is held, or locked for action capacity, does not
 * vote; this is where a holder turns some of it into a vote.
 */
function BondToVote({ bonded, spendable }: { bonded: bigint; spendable: bigint }) {
  const { run, busy, error, receipt } = useGovAction();
  const params = useChainParams();
  const live = params.data?.params as Record<string, unknown> | undefined;
  const min = BigInt(String(live?.['min_arbitrator_bond'] ?? '0'));
  const unbonding = live?.['unbonding_blocks'];
  const [amount, setAmount] = useState('');
  const problem = bondProblem(amount, bonded, spendable, min);
  const value = toSmallest(amount, KEEL);
  const submit = (e: FormEvent) => {
    e.preventDefault();
    if (problem || value === null) return;
    void run({ Bond: { role: 'Arbitrator', amount: value, consensus_key: null } }, `Bond ${amount.trim()} KEEL to vote`);
  };
  return (
    <form className="form" onSubmit={submit}>
      <p className="text-2 small">
        {bonded === 0n ? 'This account has no bonded KEEL, so it cannot vote yet. ' : ''}
        KEEL you hold, or locked for action capacity, does not vote: only bonded KEEL does. Bond some here and it votes at once, on this and every open proposal.{' '}
        {min > 0n ? `The first bond is at least ${fromSmallest(min, KEEL)} KEEL. ` : ''}
        It is bonded as an arbitrator, the bond open to any holder: an offer may then name you to rule its disputes. Unbonding returns it after {unbonding !== undefined ? `${Number(unbonding).toLocaleString('en-US')} blocks` : 'the unbonding period'}.
      </p>
      <label className="field">
        <span className="field-label">KEEL to bond</span>
        <input className="input mono" value={amount} onChange={(e) => setAmount(e.target.value)} inputMode="decimal" placeholder={min > 0n ? fromSmallest(min, KEEL) : '50000'} aria-invalid={problem !== null} required />
        {problem ? <span className="small down">{problem}</span> : <span className="small text-2">You have {fromSmallest(spendable, KEEL)} KEEL available.</span>}
      </label>
      <div className="row">
        <button type="submit" className="btn primary" disabled={busy || problem !== null || amount.trim() === ''}>
          {busy ? 'Waiting for the wallet…' : 'Bond to vote'}
        </button>
        {error && <span className="small down">{error}</span>}
      </div>
      <ReceiptLine r={receipt} />
    </form>
  );
}

/** What is wrong with unbonding `text` KEEL of an arbitrator bond, or null. */
export function unbondProblem(text: string, bonded: bigint, min: bigint): string | null {
  if (text.trim() === '') return null;
  if (!/^\d+(\.\d+)?$/.test(text.trim())) return 'A number of KEEL, such as 50000.';
  const value = toSmallest(text, KEEL);
  if (value === null) return 'KEEL has 6 decimal places at most.';
  if (value === 0n) return 'Must be above zero.';
  if (value > bonded) return `You have ${fromSmallest(bonded, KEEL)} KEEL bonded.`;
  const left = bonded - value;
  if (left > 0n && left < min) return `What stays bonded must be at least ${fromSmallest(min, KEEL)} KEEL: unbond less, or all ${fromSmallest(bonded, KEEL)}.`;
  return null;
}

/** The connected account's bond on the Governance page: what it votes with, and how to take it back. */
export function StakeCard() {
  const { w, run, busy, error, receipt } = useGovAction();
  const stake = useStake();
  const params = useChainParams();
  const live = params.data?.params as Record<string, unknown> | undefined;
  const min = BigInt(String(live?.['min_arbitrator_bond'] ?? '0'));
  const blocks = live?.['unbonding_blocks'] === undefined ? null : Number(live['unbonding_blocks']);
  const [amount, setAmount] = useState('');
  if (!w.account || !stake.data || stake.data.bonded === 0n) return null;
  const mine = stake.data.arbitrator;
  const problem = unbondProblem(amount, mine, min);
  const value = toSmallest(amount, KEEL);
  // Blocks come every five seconds.
  const days = blocks === null ? null : (blocks * 5) / 86_400;
  const submit = (e: FormEvent) => {
    e.preventDefault();
    if (problem || value === null) return;
    void run({ Unbond: { role: 'Arbitrator', amount: value } }, `Unbond ${amount.trim()} KEEL`);
  };
  return (
    <Card title={<h2>Your bond</h2>}>
      <p className="small">
        Your voting weight: <strong>{fromSmallest(stake.data.bonded, KEEL)} KEEL</strong> bonded.
      </p>
      {mine === 0n ? (
        <p className="text-2 small">This bond belongs to a validator or an observer role; it is unbonded with that role, from the command line.</p>
      ) : (
        <form className="form" onSubmit={submit}>
          <p className="text-2 small">
            Unbonding stops the amount voting at once and returns it to your balance after {blocks === null ? 'the unbonding period' : `${blocks.toLocaleString('en-US')} blocks${days !== null ? `, about ${days.toFixed(1)} days` : ''}`}. Until then it cannot be spent or bonded again.
          </p>
          <label className="field">
            <span className="field-label">KEEL to unbond</span>
            <input className="input mono" value={amount} onChange={(e) => setAmount(e.target.value)} inputMode="decimal" placeholder={fromSmallest(mine, KEEL)} aria-invalid={problem !== null} required />
            {problem && <span className="small down">{problem}</span>}
          </label>
          <div className="row">
            <button type="button" className="btn" onClick={() => setAmount(fromSmallest(mine, KEEL))}>
              All
            </button>
            <button type="submit" className="btn primary" disabled={busy || problem !== null || amount.trim() === ''}>
              {busy ? 'Waiting for the wallet…' : 'Unbond'}
            </button>
            {error && <span className="small down">{error}</span>}
          </div>
          <ReceiptLine r={receipt} />
        </form>
      )}
    </Card>
  );
}

const CHOICES: { choice: string; label: string; tone: 'good' | 'warn' | 'neutral' | 'bad' }[] = [
  { choice: 'Yes', label: 'Yes', tone: 'good' },
  { choice: 'No', label: 'No', tone: 'warn' },
  { choice: 'Abstain', label: 'Abstain', tone: 'neutral' },
  { choice: 'Veto', label: 'No with veto', tone: 'bad' },
];

export function ProposalActions({ p }: { p: Proposal }) {
  const { w, run, busy, error, receipt } = useGovAction();
  const stake = useStake();
  const canVote = p.status === 'voting';
  const canExecute = p.status === 'passed';
  if (!canVote && !canExecute) return null;
  const bonded = stake.data?.bonded;
  // Known to have nothing bonded: the chain would refuse the vote.
  const noWeight = canVote && bonded === 0n;
  return (
    <Card title={<h2>{canVote ? 'Vote' : 'Execute'}</h2>}>
      <p className="text-2 small">
        {canVote
          ? 'Your vote weighs your bonded KEEL plus delegations received; a later vote replaces an earlier one. Unbonded KEEL does not vote.'
          : 'The proposal passed. Once its timelock is over, anyone may execute it; execution applies the change in that block.'}
      </p>
      {!w.account ? (
        <ConnectPrompt what={canVote ? 'vote' : 'execute'} />
      ) : (
        <>
          {canVote && bonded !== undefined && (
            <p className="small">
              Your voting weight: <strong>{fromSmallest(bonded, KEEL)} KEEL</strong> bonded.
            </p>
          )}
          <div className="row">
            {canVote &&
              CHOICES.map((c) => (
                <button key={c.choice} type="button" className="btn" disabled={busy || noWeight} onClick={() => void run({ Vote: { proposal_id: p.id, choice: c.choice } }, `Vote ${c.label} on proposal #${p.id}`)}>
                  {c.label}
                </button>
              ))}
            {canExecute && (
              <button type="button" className="btn primary" disabled={busy} onClick={() => void run({ ExecuteProposal: { proposal_id: p.id } }, `Execute proposal #${p.id}`)}>
                Execute
              </button>
            )}
            {error && <span className="small down">{error}</span>}
          </div>
          <ReceiptLine r={receipt} />
          {canVote && stake.data && (
            <details className="bond-to-vote" open={noWeight}>
              <summary>{noWeight ? 'Bond KEEL to vote' : 'Bond more KEEL'}</summary>
              <BondToVote bonded={stake.data.bonded} spendable={stake.data.spendable} />
            </details>
          )}
        </>
      )}
    </Card>
  );
}
