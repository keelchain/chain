import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { fireEvent, render, screen, waitFor } from '@testing-library/react';
import { MemoryRouter } from 'react-router-dom';
import { beforeEach, describe, expect, it, vi } from 'vitest';

const signAndSubmit = vi.fn();
let balances = [
  { asset: 'KEEL', account_type: 'deposit', balance: '502000000000' },
  { asset: 'KEEL', account_type: 'budget_lock', balance: '100000000000' },
];
let account: { address: string } | null = { address: 'aa'.repeat(32) };

vi.mock('../wallet/WalletContext', () => ({
  useWallet: () => ({ account, busy: false, error: null, connect: vi.fn(), signAndSubmit, rpc: { account: () => Promise.resolve({ balances }) } }),
}));
vi.mock('../api/hooks', () => ({
  // The read API's shape: dotted keys under `params`.
  useParams: () => ({ data: { params: { proposal_deposit: '1000000000', voting_period_blocks: '60', quorum_bps: '3340', threshold_bps: '5000', timelock_blocks: '10', 'budget.base': '0', min_arbitrator_bond: '50000000000', unbonding_blocks: '100000' }, history: [] } }),
  useAssets: () => ({ data: [{ asset: 'KEEL', decimals: 6 }, { asset: 'USDT', decimals: 6 }, { asset: 'BTC.BTC', decimals: 8 }] }),
  useTreasury: () => ({ data: { balances: { treasury: [{ asset: 'USDT', balance: '149000000' }, { asset: 'KEEL', balance: '9995000' }] } } }),
}));
vi.mock('../network/NetworkContext', () => ({ useHref: () => (p: string) => `/testnet${p}` }));

import { ProposalActions, ProposeCard, StakeCard, bondProblem, unbondProblem } from './GovernanceActions';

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

describe('voting', () => {
  const proposal = { id: 7, status: 'voting' } as never;
  const card = () =>
    render(
      <QueryClientProvider client={new QueryClient()}>
        <MemoryRouter>
          <ProposalActions p={proposal} />
        </MemoryRouter>
      </QueryClientProvider>,
    );
  beforeEach(() => {
    signAndSubmit.mockReset();
    signAndSubmit.mockResolvedValue({ ok: true, tx_id: 'cc'.repeat(32), error: null, events: [] });
    account = { address: 'aa'.repeat(32) };
    balances = [
      { asset: 'KEEL', account_type: 'deposit', balance: '502000000000' },
      { asset: 'KEEL', account_type: 'budget_lock', balance: '100000000000' },
    ];
  });

  it('says a holder with nothing bonded cannot vote, and bonds from the same card', async () => {
    card();
    expect(await screen.findByText(/This account has no bonded KEEL, so it cannot vote yet/)).toBeTruthy();
    expect(screen.getByText('0 KEEL')).toBeTruthy();
    expect((screen.getByRole('button', { name: 'Yes' }) as HTMLButtonElement).disabled).toBe(true);
    const amount = screen.getByLabelText(/KEEL to bond/);
    fireEvent.change(amount, { target: { value: '100' } });
    expect(screen.getByText('A bond is at least 50000 KEEL.')).toBeTruthy();
    fireEvent.change(amount, { target: { value: '600000' } });
    expect(screen.getByText('You have 502000 KEEL available.')).toBeTruthy();
    fireEvent.change(amount, { target: { value: '200000' } });
    fireEvent.click(screen.getByRole('button', { name: 'Bond to vote' }));
    await waitFor(() => expect(signAndSubmit).toHaveBeenCalledTimes(1));
    expect(signAndSubmit.mock.calls[0]![0]).toEqual({ Bond: { role: 'Arbitrator', amount: 200_000_000_000n, consensus_key: null } });
  });

  it('shows the new weight and turns the vote buttons on as soon as the bond is applied, without a reload', async () => {
    signAndSubmit.mockImplementation(() => {
      // What the chain holds once the bond is in a block.
      balances = [
        { asset: 'KEEL', account_type: 'deposit', balance: '352000000000' },
        { asset: 'KEEL', account_type: 'arbitrator_bond', balance: '150000000000' },
      ];
      return Promise.resolve({ ok: true, tx_id: 'cc'.repeat(32), error: null, events: [] });
    });
    card();
    expect(await screen.findByText('0 KEEL')).toBeTruthy();
    fireEvent.change(screen.getByLabelText(/KEEL to bond/), { target: { value: '150000' } });
    fireEvent.click(screen.getByRole('button', { name: 'Bond to vote' }));
    expect(await screen.findByText('150000 KEEL')).toBeTruthy();
    expect((screen.getByRole('button', { name: 'Yes' }) as HTMLButtonElement).disabled).toBe(false);
  });

  it('lets an account with a bond vote', async () => {
    // What the chain records after `Bond { role: Arbitrator }`, plus a validator bond: both count.
    balances = [...balances, { asset: 'KEEL', account_type: 'arbitrator_bond', balance: '150000000000' }, { asset: 'KEEL', account_type: 'stake_bond', balance: '50000000000' }];
    card();
    expect(await screen.findByText('200000 KEEL')).toBeTruthy();
    fireEvent.click(screen.getByRole('button', { name: 'Yes' }));
    await waitFor(() => expect(signAndSubmit).toHaveBeenCalledTimes(1));
    expect(signAndSubmit.mock.calls[0]![0]).toEqual({ Vote: { proposal_id: 7, choice: 'Yes' } });
  });

  it('checks a bond amount', () => {
    const K = 1_000_000n;
    expect(bondProblem('', 0n, 10n * K, 5n * K)).toBeNull();
    expect(bondProblem('abc', 0n, 10n * K, 5n * K)).not.toBeNull();
    expect(bondProblem('0', 0n, 10n * K, 5n * K)).toBe('Must be above zero.');
    expect(bondProblem('5', 0n, 10n * K, 5n * K)).toBeNull();
    // Adding to an existing bond has no minimum of its own.
    expect(bondProblem('1', 5n * K, 10n * K, 5n * K)).toBeNull();
  });
});

describe('your bond', () => {
  const card = () =>
    render(
      <QueryClientProvider client={new QueryClient()}>
        <MemoryRouter>
          <StakeCard />
        </MemoryRouter>
      </QueryClientProvider>,
    );
  beforeEach(() => {
    signAndSubmit.mockReset();
    signAndSubmit.mockResolvedValue({ ok: true, tx_id: 'cc'.repeat(32), error: null, events: [] });
    account = { address: 'aa'.repeat(32) };
  });

  it('is not shown to an account with nothing bonded', async () => {
    balances = [{ asset: 'KEEL', account_type: 'deposit', balance: '502000000000' }];
    const { container } = card();
    await new Promise((r) => setTimeout(r, 20));
    expect(container.textContent).toBe('');
  });

  it('unbonds part or all of an arbitrator bond, and says when it comes back', async () => {
    balances = [{ asset: 'KEEL', account_type: 'arbitrator_bond', balance: '150000000000' }];
    card();
    expect(await screen.findByText('150000 KEEL')).toBeTruthy();
    expect(screen.getByText(/after 100,000 blocks, about 5\.8 days/)).toBeTruthy();
    const amount = screen.getByLabelText(/KEEL to unbond/);
    fireEvent.change(amount, { target: { value: '120000' } });
    expect(screen.getByText(/What stays bonded must be at least 50000 KEEL: unbond less, or all 150000\./)).toBeTruthy();
    fireEvent.click(screen.getByRole('button', { name: 'All' }));
    fireEvent.click(screen.getByRole('button', { name: 'Unbond' }));
    await waitFor(() => expect(signAndSubmit).toHaveBeenCalledTimes(1));
    expect(signAndSubmit.mock.calls[0]![0]).toEqual({ Unbond: { role: 'Arbitrator', amount: 150_000_000_000n } });
  });

  it('checks an unbond amount', () => {
    const K = 1_000_000n;
    expect(unbondProblem('100', 150n * K, 50n * K)).toBeNull();
    expect(unbondProblem('150', 150n * K, 50n * K)).toBeNull();
    expect(unbondProblem('151', 150n * K, 50n * K)).toBe('You have 150 KEEL bonded.');
    expect(unbondProblem('0', 150n * K, 50n * K)).toBe('Must be above zero.');
  });
});
