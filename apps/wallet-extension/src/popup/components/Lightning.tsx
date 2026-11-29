import { useEffect, useState } from 'react';
import { fetchLightningInfo, requestDepositInvoice, type DepositInvoice, type LightningInfo } from '../../core/lightning';
import { Address } from './Address';

/** What is wrong with a Lightning deposit of `text` sats, or null. */
export function depositProblem(text: string, info: LightningInfo | null): string | null {
  if (text === '') return null;
  if (!/^\d+$/.test(text)) return 'A whole number of sats.';
  const sats = Number(text);
  if (sats === 0) return 'Must be above zero.';
  if (info?.maxDepositSat !== null && info?.maxDepositSat !== undefined && sats > info.maxDepositSat) {
    return `The most this network can take right now is ${info.maxDepositSat.toLocaleString('en-US')} sats.`;
  }
  return null;
}

/**
 * Receive BTC over Lightning: ask the network for an invoice for an amount,
 * pay it from any Lightning wallet, and the account is credited BTC.BTC in
 * seconds. The invoice names this account, so only this account is credited.
 */
export function LightningDeposit({ base, owner, networkId, onPaid }: { base: string; owner: string; networkId: string; onPaid: () => void }) {
  const [open, setOpen] = useState(false);
  const [info, setInfo] = useState<LightningInfo | null>(null);
  const [unreachable, setUnreachable] = useState<string | null>(null);
  const [amount, setAmount] = useState('');
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [invoice, setInvoice] = useState<DepositInvoice | null>(null);
  const [now, setNow] = useState(() => Math.floor(Date.now() / 1000));

  useEffect(() => {
    if (!open) return;
    let live = true;
    setUnreachable(null);
    fetchLightningInfo(base).then(
      (i) => { if (live) setInfo(i); },
      (e: unknown) => { if (live) setUnreachable(e instanceof Error ? e.message : String(e)); },
    );
    return () => { live = false; };
  }, [open, base]);
  // The countdown on an open invoice.
  useEffect(() => {
    if (!invoice) return;
    const t = setInterval(() => setNow(Math.floor(Date.now() / 1000)), 1000);
    return () => clearInterval(t);
  }, [invoice]);

  const problem = depositProblem(amount, info);
  const blocked = unreachable ?? info?.unavailable ?? null;
  const left = invoice ? invoice.expiresAt - now : 0;
  const ask = () => {
    setBusy(true);
    setError(null);
    requestDepositInvoice(base, owner, BigInt(amount)).then(
      (i) => { setInvoice(i); setBusy(false); },
      (e: unknown) => { setError(e instanceof Error ? e.message : String(e)); setBusy(false); },
    );
  };

  if (!open) {
    return (
      <p className="small">
        <a href="#" onClick={(e) => { e.preventDefault(); setOpen(true); }}>Receive BTC over Lightning instead</a>
      </p>
    );
  }
  return (
    <div className="lightning">
      <div className="label">Lightning deposit · credited as BTC.BTC</div>
      {blocked ? (
        <p className="notice small">{blocked.charAt(0).toUpperCase() + blocked.slice(1)}{blocked.endsWith('.') ? '' : '.'} A deposit on the Bitcoin chain still works.</p>
      ) : invoice ? (
        <>
          <p className="muted small">Pay this invoice for <b>{Number(amount).toLocaleString('en-US')} sats</b> from any Lightning wallet. It credits this account and no other. {left > 0 ? `It expires in ${Math.floor(left / 60)} min ${left % 60} s.` : <b>It has expired: do not pay it. Ask for a new one.</b>}</p>
          <Address value={invoice.paymentRequest} />
          <p className="notice small">{networkId === 'testnet' ? 'Bitcoin signet Lightning only. ' : ''}Pay it once, for exactly this amount. The balance above updates a few seconds after the payment settles.</p>
          <div className="row">
            <button className="mini" onClick={onPaid}>I paid: refresh</button>
            <button className="mini" onClick={() => { setInvoice(null); setAmount(''); }}>New invoice</button>
          </div>
        </>
      ) : (
        <>
          <p className="muted small">Enter the amount, get an invoice, pay it from a Lightning wallet.{info?.maxDepositSat ? ` Up to ${info.maxDepositSat.toLocaleString('en-US')} sats right now.` : ''}</p>
          <form className="row" onSubmit={(e) => { e.preventDefault(); if (!problem && amount) ask(); }}>
            <input value={amount} inputMode="numeric" placeholder="Amount in sats" aria-label="Amount in sats" aria-invalid={problem !== null} onChange={(e) => setAmount(e.target.value.trim())} />
            <button type="submit" disabled={busy || !amount || problem !== null || (!info && !unreachable)}>{busy ? '…' : 'Get invoice'}</button>
          </form>
          {problem && <p className="error">{problem}</p>}
          {error && <p className="error">{error}</p>}
        </>
      )}
    </div>
  );
}
