import { useEffect, useState } from 'react';
import { CopyPhrase } from '../components/CopyPhrase';
import { call, type UiState } from '../ui';
import { NETWORKS } from '../../core/networks';

import { currentSite, enableSiteAccess, isBuiltInSite, type CurrentSite } from '../components/SiteAccess';

export function Settings({ state, onState }: { state: UiState; onState: (s: UiState) => void }) {
  const [error, setError] = useState<string | null>(null);
  const [removing, setRemoving] = useState<number | null>(null);
  const [sites, setSites] = useState<string[]>([]);
  const [hereSite, setHereSite] = useState<CurrentSite | null>(null);
  const here = hereSite !== null && !isBuiltInSite(hereSite.origin) ? hereSite.origin : null;
  const [siteInput, setSiteInput] = useState('');
  const [netName, setNetName] = useState('');
  const [netRpc, setNetRpc] = useState('');
  const [netExplorer, setNetExplorer] = useState('');
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    void call<{ sites: string[] }>('listSites').then((r) => setSites(r.sites), () => undefined);
    void currentSite().then(setHereSite);
  }, []);

  const enableSite = async (origin: string) => {
    setBusy(true);
    try {
      // The permission prompt must come from this click, in the popup.
      const r = await enableSiteAccess(origin, hereSite !== null && hereSite.origin === origin ? hereSite.tabId : null);
      setSites(r.sites);
      setSiteInput('');
      setError(null);
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    } finally {
      setBusy(false);
    }
  };
  const disableSite = (origin: string) => call<{ sites: string[] }>('disableSite', { origin }).then((r) => { setSites(r.sites); setError(null); }, (e: unknown) => setError(e instanceof Error ? e.message : String(e)));
  const [minutes, setMinutes] = useState(String(state.settings.autoLockMinutes));
  const [password, setPassword] = useState('');
  const [mnemonic, setMnemonic] = useState<string | null>(null);
  const [logoutPassword, setLogoutPassword] = useState('');
  const [rename, setRename] = useState('');

  const act = (method: string, params?: unknown) => call<UiState>(method, params).then((s) => { onState(s); setError(null); }, (e: unknown) => setError(e instanceof Error ? e.message : String(e)));

  return (
    <div className="page">
      <div className="card">
        <div className="label">Connected sites on {state.network.name}</div>
        {state.connectedOrigins.length === 0 ? <p className="muted">None.</p> : (
          <ul className="list">
            {state.connectedOrigins.map((o) => (
              <li key={o}><span>{o}</span><button className="mini" onClick={() => void act('disconnectOrigin', { origin: o })}>Disconnect</button></li>
            ))}
          </ul>
        )}
      </div>
      <div className="card">
        <div className="label">Auto-lock after (minutes)</div>
        <div className="row">
          <input type="number" min={1} max={1440} value={minutes} onChange={(e) => setMinutes(e.target.value)} />
          <button onClick={() => void act('setAutoLock', { minutes: Number(minutes) })}>Save</button>
        </div>
      </div>
      <div className="card">
        <div className="label">New deposits go to</div>
        <div className="row">
          <label className="small"><input type="radio" name="depositsTo" checked={state.settings.depositsTo !== 'wallet'} onChange={() => void act('setDepositsTo', { to: 'keel' })} /> Keel (default)</label>
          <label className="small"><input type="radio" name="depositsTo" checked={state.settings.depositsTo === 'wallet'} onChange={() => void act('setDepositsTo', { to: 'wallet' })} /> Your wallet</label>
        </div>
        <p className="muted small">
          <b>Keel</b>: deposits land in the network vault, signed by the observer set, and your balance trades at once. <b>Your wallet</b>: deposits land at addresses only your seed phrase controls, outside Keel; you move coins to Keel when you want to trade. Coins in your wallet have no observer set behind them: a lost phrase loses them. Nothing already deposited changes.
        </p>
      </div>
      <div className="card">
        <div className="label">Accounts</div>
        <table className="balances">
          <tbody>
            {state.accounts.map((a) => (
              <tr key={a.index}>
                <td>{a.name}{a.index === state.activeIndex ? ' · active' : ''}<div className="muted small mono">{a.address.slice(0, 10)}…{a.address.slice(-6)}</div></td>
                <td className="num">
                  {a.index === 0 ? null : removing === a.index ? (
                    <>
                      <button className="mini" onClick={() => void act('removeAccount', { index: a.index }).then(() => setRemoving(null))}>Confirm</button>{' '}
                      <button className="mini" onClick={() => setRemoving(null)}>Keep</button>
                    </>
                  ) : (
                    <button className="mini" onClick={() => setRemoving(a.index)}>Remove</button>
                  )}
                </td>
              </tr>
            ))}
          </tbody>
        </table>
        <p className="muted small">Removing an account only takes it off this list. Its address and anything it holds stay on the chain, and adding an account again brings it back with the same address. The first account always stays.</p>
        <div className="label">Rename active account</div>
        <div className="row">
          <input value={rename} maxLength={24} placeholder={state.accounts.find((a) => a.index === state.activeIndex)?.name ?? ''} onChange={(e) => setRename(e.target.value)} />
          <button onClick={() => void act('renameAccount', { index: state.activeIndex, name: rename }).then(() => setRename(''))}>Save</button>
        </div>
      </div>
      <div className="card">
        <div className="label">Seed phrase</div>
        <p className="muted small">Enter your password to reveal it. Never share it.</p>
        <div className="row">
          <input type="password" value={password} onChange={(e) => setPassword(e.target.value)} placeholder="Password" autoComplete="current-password" />
          <button onClick={() => void call<{ mnemonic: string }>('revealMnemonic', { password }).then((r) => { setMnemonic(r.mnemonic); setError(null); }, (e: unknown) => setError(String(e instanceof Error ? e.message : e)))}>Reveal</button>
        </div>
        {mnemonic && <p className="words-inline">{mnemonic}</p>}
        {mnemonic && <CopyPhrase phrase={mnemonic} />}
      </div>
      <div className="card">
        <div className="label">Log out</div>
        <p className="muted small">Removes this wallet and its accounts from the browser and returns to the first screen, where you create a wallet or import one. Coins and balances are not touched, but only the seed phrase brings this wallet back: reveal it above and store it first. To keep the wallet here and only close it, use <b>Lock</b>.</p>
        <div className="row">
          <input type="password" value={logoutPassword} onChange={(e) => setLogoutPassword(e.target.value)} placeholder="Password" autoComplete="current-password" />
          <button className="danger" disabled={!logoutPassword} onClick={() => { if (confirm('Log out and remove this wallet from the browser? Only its seed phrase can restore it.')) void act('resetWallet', { password: logoutPassword }); }}>Log out</button>
        </div>
      </div>
      <div className="card">
        <div className="label">Sites that can use the wallet</div>
        <p className="muted small">Keelchain's own sites and localhost always can. Enable any other site here; the browser asks for permission once.</p>
        {here && !sites.includes(here) && (
          <div className="row">
            <span className="small">{here}</span>
            <button disabled={busy} onClick={() => void enableSite(here)}>Enable on this site</button>
          </div>
        )}
        <div className="row">
          <input value={siteInput} placeholder="https://exchange.example" onChange={(e) => setSiteInput(e.target.value)} />
          <button disabled={busy || siteInput.trim().length === 0} onClick={() => { try { void enableSite(new URL(siteInput.trim()).origin); } catch { setError('Enter a site URL.'); } }}>Enable</button>
        </div>
        {sites.length > 0 && (
          <ul className="list">
            {sites.map((o) => (
              <li key={o}><span>{o}</span><button className="mini" onClick={() => void disableSite(o)}>Remove</button></li>
            ))}
          </ul>
        )}
      </div>
      <div className="card">
        <div className="label">Networks</div>
        <ul className="list">
          {state.networks.map((n) => (
            <li key={n.id}>
              <span>{n.name} <span className="muted small">{n.placeholder ? 'not live yet' : `chain ${n.chainId}${n.rpc ? ` · ${n.rpc}` : ''}`}</span></span>
              <span className="row">
                {n.id === state.network.id
                  ? <span className="muted small" aria-current="true">In use</span>
                  : <button className="mini" disabled={busy || n.placeholder} title={n.placeholder ? `${n.name} is not live yet` : `Switch the wallet to ${n.name}`} onClick={() => { setBusy(true); void act('switchNetwork', { id: n.id }).finally(() => setBusy(false)); }}>Use</button>}
                {!NETWORKS.some((b) => b.id === n.id) && <button className="mini" onClick={() => void act('removeNetwork', { id: n.id })}>Remove</button>}
              </span>
            </li>
          ))}
        </ul>
        <p className="muted small">The wallet signs for one network at a time, and an action signed for one is refused by every other. Your address is the same on each; your balances are not. Switching tells the sites you are connected to.</p>
        <p className="muted small">Add a network you run or were given; its chain id is read from the RPC.</p>
        <div className="row"><input value={netName} placeholder="Name" onChange={(e) => setNetName(e.target.value)} /></div>
        <div className="row"><input value={netRpc} placeholder="https://host/rpc" onChange={(e) => setNetRpc(e.target.value)} /></div>
        <div className="row">
          <input value={netExplorer} placeholder="Explorer URL (optional)" onChange={(e) => setNetExplorer(e.target.value)} />
          <button disabled={busy} onClick={() => { setBusy(true); void act('addNetwork', { name: netName, rpc: netRpc, explorer: netExplorer }).then(() => { setNetName(''); setNetRpc(''); setNetExplorer(''); }).finally(() => setBusy(false)); }}>Add</button>
        </div>
      </div>
      {error && <p className="error">{error}</p>}
    </div>
  );
}
