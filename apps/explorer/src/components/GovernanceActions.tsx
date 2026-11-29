import { useQueryClient } from '@tanstack/react-query';
import { useState, type FormEvent } from 'react';
import { Link } from 'react-router-dom';
import type { Receipt } from '@keelchain/sdk';
import { useParams as useChainParams } from '../api/hooks';
import type { Proposal } from '../api/types';
import { PROPOSAL_FORMS, buildKind, formFor, type Values } from '../lib/proposals';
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

/** Flatten `/v1/params` one level into the dotted keys `ParamChange` takes. */
function paramKeys(params: unknown): string[] {
  if (!params || typeof params !== 'object') return [];
  const out: string[] = [];
  for (const [k, v] of Object.entries(params as Record<string, unknown>)) {
    if (v && typeof v === 'object' && !Array.isArray(v)) {
      for (const inner of Object.keys(v as Record<string, unknown>)) out.push(`${k}.${inner}`);
    } else {
      out.push(k);
    }
  }
  return out.sort();
}

/** What a proposal must clear, from the live parameters. */
function RulesLine({ params }: { params: unknown }) {
  const p = (params ?? {}) as Record<string, unknown>;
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
  const keys = paramKeys(params.data);
  const paramsHref = useHref()('/governance/params');
  const set = (name: string, value: string) => {
    setValues((v) => ({ ...v, [name]: value }));
    setInvalid(null);
  };
  const submit = (e: FormEvent) => {
    e.preventDefault();
    const built = buildKind(kind, values);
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
      <RulesLine params={params.data} />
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
          {form.fields.map((f) => (
            <label className="field" key={`${kind}.${f.name}`}>
              <span className="field-label">{f.label}</span>
              {f.type === 'bool' ? (
                <select className="input" value={values[f.name] ?? 'false'} onChange={(e) => set(f.name, e.target.value)}>
                  <option value="true">Yes</option>
                  <option value="false">No</option>
                </select>
              ) : f.type === 'addresses' || f.type === 'json' ? (
                <textarea className="input mono" rows={f.type === 'json' ? 6 : 4} value={values[f.name] ?? ''} onChange={(e) => set(f.name, e.target.value)} placeholder={f.placeholder} spellCheck={false} required />
              ) : (
                <input
                  className={`input${f.type === 'text' ? '' : ' mono'}`}
                  value={values[f.name] ?? ''}
                  onChange={(e) => set(f.name, e.target.value)}
                  placeholder={f.placeholder}
                  inputMode={f.type === 'amount' || f.type === 'int' ? 'numeric' : undefined}
                  list={kind === 'ParamChange' && f.name === 'key' ? 'param-keys' : undefined}
                  spellCheck={false}
                  required
                />
              )}
              {f.hint && <span className="small text-2">{f.hint}</span>}
            </label>
          ))}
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

const CHOICES: { choice: string; label: string; tone: 'good' | 'warn' | 'neutral' | 'bad' }[] = [
  { choice: 'Yes', label: 'Yes', tone: 'good' },
  { choice: 'No', label: 'No', tone: 'warn' },
  { choice: 'Abstain', label: 'Abstain', tone: 'neutral' },
  { choice: 'Veto', label: 'No with veto', tone: 'bad' },
];

export function ProposalActions({ p }: { p: Proposal }) {
  const { w, run, busy, error, receipt } = useGovAction();
  const canVote = p.status === 'voting';
  const canExecute = p.status === 'passed';
  if (!canVote && !canExecute) return null;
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
          <div className="row">
            {canVote &&
              CHOICES.map((c) => (
                <button key={c.choice} type="button" className="btn" disabled={busy} onClick={() => void run({ Vote: { proposal_id: p.id, choice: c.choice } }, `Vote ${c.label} on proposal #${p.id}`)}>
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
        </>
      )}
    </Card>
  );
}
