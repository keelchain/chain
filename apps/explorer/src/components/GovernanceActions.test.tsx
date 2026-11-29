import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { fireEvent, render, screen, waitFor } from '@testing-library/react';
import { MemoryRouter } from 'react-router-dom';
import { beforeEach, describe, expect, it, vi } from 'vitest';

const signAndSubmit = vi.fn();
let account: { address: string } | null = { address: 'aa'.repeat(32) };

vi.mock('../wallet/WalletContext', () => ({
  useWallet: () => ({ account, busy: false, error: null, connect: vi.fn(), signAndSubmit }),
}));
vi.mock('../api/hooks', () => ({
  // The read API's shape: dotted keys under `params`.
  useParams: () => ({ data: { params: { proposal_deposit: '1000000000', voting_period_blocks: '60', quorum_bps: '3340', threshold_bps: '5000', timelock_blocks: '10', 'budget.base': '0' }, history: [] } }),
  useAssets: () => ({ data: [{ asset: 'KEEL', decimals: 6 }, { asset: 'USDT', decimals: 6 }, { asset: 'BTC.BTC', decimals: 8 }] }),
  useTreasury: () => ({ data: { balances: { treasury: [{ asset: 'USDT', balance: '149000000' }, { asset: 'KEEL', balance: '9995000' }] } } }),
}));
vi.mock('../network/NetworkContext', () => ({ useHref: () => (p: string) => `/testnet${p}` }));

import { ProposeCard } from './GovernanceActions';

const TO = 'bb'.repeat(32);
function mount() {
  return render(
    <QueryClientProvider client={new QueryClient()}>
      <MemoryRouter>
        <ProposeCard />
      </MemoryRouter>
    </QueryClientProvider>,
  );
}

describe('new proposal card', () => {
  beforeEach(() => {
    signAndSubmit.mockReset();
    signAndSubmit.mockResolvedValue({ ok: true, tx_id: 'cc'.repeat(32), error: null, events: [] });
    account = { address: 'aa'.repeat(32) };
  });

  it('states the rules in force from the live parameters', () => {
    mount();
    expect(screen.getByText(/deposit of 1,000 KEEL, 60 blocks of voting, 33\.4% of bonded KEEL/)).toBeTruthy();
  });

  it('proposes a treasury spend through the wallet', async () => {
    mount();
    fireEvent.change(screen.getByLabelText(/^Proposal/), { target: { value: 'TreasurySpend' } });
    fireEvent.change(screen.getByLabelText(/Recipient/), { target: { value: TO } });
    fireEvent.change(screen.getByLabelText(/Asset/), { target: { value: 'USDT' } });
    fireEvent.change(screen.getByLabelText(/Amount/), { target: { value: '2.5' } });
    expect(screen.getByText(/The treasury holds 149 USDT\. You are proposing 2,500,000 smallest units\./)).toBeTruthy();
    fireEvent.click(screen.getByRole('button', { name: 'Propose' }));
    await waitFor(() => expect(signAndSubmit).toHaveBeenCalledTimes(1));
    expect(signAndSubmit.mock.calls[0]![0]).toEqual({
      Propose: { title: 'Pay 2.5 USDT from the treasury', description: '', kind: { TreasurySpend: { to: TO, asset: 'USDT', amount: 2_500_000n } } },
    });
    await waitFor(() => expect(screen.getByText('Applied')).toBeTruthy());
  });

  it('says what is wrong instead of asking the wallet to sign it', async () => {
    mount();
    fireEvent.change(screen.getByLabelText(/^Proposal/), { target: { value: 'TreasurySpend' } });
    fireEvent.change(screen.getByLabelText(/Recipient/), { target: { value: 'not-an-address' } });
    fireEvent.change(screen.getByLabelText(/Asset/), { target: { value: 'USDT' } });
    fireEvent.change(screen.getByLabelText(/Amount/), { target: { value: '5' } });
    fireEvent.click(screen.getByRole('button', { name: 'Propose' }));
    expect(await screen.findByText(/Recipient: an address is 64 hex characters/)).toBeTruthy();
    expect(signAndSubmit).not.toHaveBeenCalled();
  });

  it('offers the registered assets as a list and checks the amount as it is typed', async () => {
    mount();
    fireEvent.change(screen.getByLabelText(/^Proposal/), { target: { value: 'TreasurySpend' } });
    const asset = screen.getByLabelText(/Asset/) as HTMLSelectElement;
    expect(asset.tagName).toBe('SELECT');
    expect([...asset.options].map((o) => o.value)).toEqual(['', 'BTC.BTC', 'KEEL', 'USDT']);
    fireEvent.change(screen.getByLabelText(/Recipient/), { target: { value: TO } });
    fireEvent.change(asset, { target: { value: 'USDT' } });
    const amount = screen.getByLabelText(/Amount/);
    for (const [typed, says] of [
      ['150', /The treasury holds 149 USDT\./],
      ['0', /Must be above zero\./],
      ['1.2345678', /USDT has 6 decimal places at most\./],
      ['abc', /A number such as 25 or 2\.5\./],
    ] as const) {
      fireEvent.change(amount, { target: { value: typed } });
      expect(screen.getByText(says)).toBeTruthy();
      expect(amount.getAttribute('aria-invalid')).toBe('true');
    }
    fireEvent.change(amount, { target: { value: '150' } });
    fireEvent.click(screen.getByRole('button', { name: 'Propose' }));
    expect(await screen.findByText(/Amount: the treasury holds 149 USDT/)).toBeTruthy();
    expect(signAndSubmit).not.toHaveBeenCalled();
  });

  it('suggests the real parameter keys', () => {
    mount();
    expect([...document.querySelectorAll('#param-keys option')].map((o) => (o as HTMLOptionElement).value)).toContain('budget.base');
  });

  it('still proposes a parameter change, with the proposer own title', async () => {
    mount();
    fireEvent.change(screen.getByLabelText(/Parameter/), { target: { value: 'quorum_bps' } });
    fireEvent.change(screen.getByLabelText(/New value/), { target: { value: '4000' } });
    fireEvent.change(screen.getByLabelText(/^Title/), { target: { value: 'Raise the quorum' } });
    fireEvent.click(screen.getByRole('button', { name: 'Propose' }));
    await waitFor(() => expect(signAndSubmit).toHaveBeenCalledTimes(1));
    expect(signAndSubmit.mock.calls[0]![0]).toEqual({ Propose: { title: 'Raise the quorum', description: '', kind: { ParamChange: { key: 'quorum_bps', value: 4000n } } } });
  });

  it('asks to connect a wallet first', () => {
    account = null;
    mount();
    expect(screen.getByRole('button', { name: /Connect Keel Wallet to propose/ })).toBeTruthy();
    expect(screen.queryByLabelText(/^Proposal/)).toBeNull();
  });
});
