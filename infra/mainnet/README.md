# Launching a network with real keys

The steps from nothing to a running network whose keys were never typed,
printed or held by one machine that should not hold them. The same steps
work for a rehearsal: use a `mainnet-staging` GitHub environment and test
external networks, and everything below runs the same.

The deploy itself is the one in `infra/testnet/` (`README.md` there lists
every variable). What differs for mainnet is how the keys are made and
what the deploy refuses.

## What the deploy refuses on mainnet

With `KEEL_EXTERNAL_NETWORK=mainnet`, the deploy and the programs stop
with a message, before anything is changed, when:

| What | Why |
|---|---|
| A host's key comes from a GitHub secret (a seed or a consensus key) | Keys live on their host only. A seed is also a 64-bit number: a guessable key |
| Fewer than three hosts | With one or two, a single host's keys could sign for the vault, credit a deposit or decide a block |
| The deploy is not run from `main`, or asks for a chain reset | Mainnet runs `main`, and its balances are real |
| `KEEL_SIGNER_MODE` is `local` | That signer holds the whole vault key on one host. The observer itself also refuses a `local:` signer on a main network |
| `AGE_RECIPIENT` is not set | A host's backup contains its keys and must be encrypted |
| `KEEL_ATTESTER` or `KEEL_ARBITRATOR` is not set | They would default to host 0's hot key |
| `KEEL_FAUCET_SECRET` is set | There is no faucet on mainnet |
| `KEEL_ALLOCATION` is not `default`, or `KEEL_TEAM_GRANTS` does not add up to 10000 | The allocation is part of the genesis, and any team share left ungranted would sit in a reserve that nothing can ever move |
| `KEEL_BTC_CHECKPOINT` is not set, or is a header of another Bitcoin network | Without it no Bitcoin deposit is credited until a checkpoint vote passes, which takes nine days on mainnet |

Mainnet also starts from its own parameters,
`infra/mainnet/genesis-params.json`: seven days to vote and two days of
timelock, 21 days to unbond, three Bitcoin confirmations, a daily deposit
cap per network and a small Lightning pool. Read the file before the
launch; every number in it is a choice, and a vote can change each one
afterwards.

## The keys, and who holds each

| Key | Made by | Lives | Can do |
|---|---|---|---|
| Consensus key, per host | `keys.sh` | On its host, in a root-only file | Sign blocks. Nothing else: it owns no balance |
| Observer key, per host | `keys.sh` | On its host | Attest deposits and payouts, relay Bitcoin headers, hand in proofs of conflicting votes; the host's operating account. It holds no bond: the host's validator account answers for it |
| Validator account, per host | You, in Keel Wallet or offline | Never on a host or in GitHub | Owns the bond, earns the rewards, votes. The genesis makes it the backer of its host's observer: what that observer is slashed for, this bond pays |
| Attester, arbitrator | You, in Keel Wallet or offline | Never on a host or in GitHub | Run a client; rule disputes |
| Vault key | The TSS ceremony | Nowhere as a whole: one share per signer host | `t` shares together sign a payout the chain authorised |
| Share passphrase, one per host | `keys.sh` | Its own host only | Decrypt that host's share, and no other |
| Signer transport key | `keys.sh` | Every signer host | Lets the signers recognise each other; signs nothing |
| Backup identity | `keys.sh` | Offline only | Open every host backup |

## What one compromised host gives an attacker

With the keys split this way and at least three hosts at different
providers:

| The attacker has | Can they | Why not |
|---|---|---|
| One host's consensus key | forge or reverse a block | A block needs two thirds of the validators |
| One host's observer key | credit a deposit that did not happen | A deposit needs a quorum of observers (and Bitcoin and Ethereum deposits are checked against proofs, so they cannot be invented at all). An observer that attests against the quorum loses its seat, and its backer's bond is burned |
| One host's observer key | feed the chain a false view of Bitcoin | A relayed header is accepted only with valid proof of work on the branch with the most work; a wrong one changes nothing |
| One host's share of the vault and its passphrase | move the vault | A payout needs `t` shares, and each signer checks the chain authorised it |
| One host's operating account | pass a proposal or spend the treasury | It has no bond, so no vote; the treasury moves only by a passed proposal |

What they can do with one host: stop that host, read what it reads, and
spend its operating float (kept small). A Lightning node is the
exception: it is hot by nature, and what it can lose is the pool the
chain lent it, which is capped.

This does not hold with a single host. There every threshold is one.

## Steps

1. **On your own machine** (encrypted disk, not a server), install the
   tools (`docs/install.md`) plus `age` and `openssl`.

2. **Make the owner accounts** in Keel Wallet, or on an offline machine
   with `keel keygen --out <file>`: one validator account per host, one
   attester, one arbitrator. Write down their addresses. Their keys are
   never given to anything below.

3. **Generate the rest:**

   ```
   infra/mainnet/keys.sh generate --hosts 3 --out ~/keel-mainnet-keys \
     --validator-accounts <a0>,<a1>,<a2> --attester <address> --arbitrator <address>
   ```

   It writes each key to a file only you can read, prints addresses and
   public keys only, and ends with `MANIFEST.txt`: every file, what it is,
   and where it has to go.

4. **Check, then store.** `keys.sh verify --out ~/keel-mainnet-keys`
   re-derives every public value from the files. Copy
   `backup-identity.txt` to its two offline homes and read the copies
   back. Keep a second copy of the host keys offline as well.

5. **Put each host's keys on that host**, over your own SSH session,
   once per host:

   ```
   infra/mainnet/keys.sh install --out ~/keel-mainnet-keys --index 0 --host <user@host0>
   ```

   The keys land in `/etc/keelchain/keys`, readable by root only. They
   travel on the session's standard input, never as an argument.

   **Create the GitHub environment** (`mainnet`) with required reviewers,
   then publish the public values, which is all the deploy needs:

   ```
   infra/mainnet/keys.sh publish --out ~/keel-mainnet-keys --repo <owner/repo> --env mainnet
   ```

   No key goes to GitHub. Someone who controls the repository or its
   workflows can deploy code, which is why the environment has required
   reviewers, but cannot read a key.

6. **Set what the script does not:** `DEPLOY_HOSTS`, `KEEL_CHAIN_ID`,
   `KEEL_EXTERNAL_NETWORK=mainnet`, `KEEL_ALLOCATION=default`,
   `KEEL_BTC_CHECKPOINT` (the one line `infra/mainnet/btc-checkpoint.sh`
   prints when run against a Bitcoin node you trust, shortly before the
   deploy; it also prints the block hash, which anyone can compare with
   their own node),
   `KEEL_TEAM_GRANTS` (every team address with its share, adding up to
   10000: `<address>:6000,<address>:4000`), the SSH
   deploy key and the service credentials (`infra/testnet/README.md`).

7. **Prepare the hosts** (`infra/testnet/prepare-host.sh`), run the
   **TSS ceremony** workflow so each host makes its share of the vault
   key, and check every host reports the same vault public key.

8. **Deploy.** The workflow builds the genesis from public keys only and
   publishes it with its hash. Record both.

9. **Before any coin of value arrives:** restore one host from its
   encrypted backup onto a clean machine, and sign a test payout with one
   signer switched off. If either fails, stop.

10. **Destroy the working folder** (`shred -u` each file) once the
    offline copies are proven and the network runs.

## Signing as an operator afterwards

Nothing on a host signs with the owner accounts. To vote, bond or change
a role, use Keel Wallet with the explorer, or on an offline machine:

```
keel sign --secret-file validator-account.key --nonce <n> gov vote <id> Yes > signed.json
```

and submit `signed.json` from an online machine. `keel send`, `keel sign`
and `keel ensure-capacity` take the key from `--secret-file` or the
`KEEL_SECRET` variable; a key is not typed on a command line.

Nothing routine needs a vote. The chain's view of Bitcoin is kept current
by the observers' header relay, which the chain checks by proof of work,
and a validator's conflicting votes are punished on the proof alone. What
does need the validator accounts is a decision: an upgrade, a parameter,
a new client's attester seat, a slash. Those are proposed from any
account with the deposit and pass when the validator accounts vote, by
hand, over the seven days the vote is open.

If a validator account is ever jailed (its host's consensus key signed
conflicting votes, which means the key was stolen or the host was run
twice), find out why first, then after the week:

```
keel sign --secret-file validator-account.key --nonce <n> stake unjail > signed.json
```
