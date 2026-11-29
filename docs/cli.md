# Command line reference

Every command of every Keel program, generated from the programs' own
`--help` by `infra/dev/cli-reference.py`. A command that is not on this
page does not exist. `install.md` is how to get the programs.

122 commands.

Three things hold everywhere:

- **Amounts are whole numbers in smallest units.** 1 KEEL is 1,000,000
  orcas and 1 USDT is 1,000,000, so `1000000` is one of either.
- **`keel send` signs an action and submits it.** It takes the node as
  `--rpc` and the chain as `--chain-id`; with `--wait <seconds>` it prints
  the receipt instead of the transaction id. `endpoints.md` has each
  network's values: `--rpc $KEEL_RPC --chain-id $KEEL_CHAIN_ID`. The
  examples below leave both out.
- **The signing key is not typed on the command line.** `keel send`,
  `keel sign` and `keel ensure-capacity` take it, in this order, from
  `--secret-file <file>` (a file only its owner can read, as `keel keygen
  --out <file>` writes it), from the `KEEL_SECRET` environment variable, or
  from `--secret <hex>`. Anything on a command line is visible to every
  user of the machine while the command runs, so `--secret` is for a
  devnet; `--secret -` reads the key from standard input. The examples
  below assume `KEEL_SECRET` is set or `--secret-file` is added.

Each entry is the command's own description, an example with sample
values, and the program's usage and options word for word.

## `keel`

The client: keys, reads, and every action an account can sign.

- [`keel genesis-from-export`](#keel-genesis-from-export)
- [`keel genesis-build`](#keel-genesis-build)
- [`keel load`](#keel-load)
- [`keel keygen`](#keel-keygen)
- [`keel address`](#keel-address)
- [`keel status`](#keel-status)
- [`keel account`](#keel-account)
- [`keel deposit-address`](#keel-deposit-address)
- [`keel book`](#keel-book)
- [`keel receipt`](#keel-receipt)
- [`keel sign deposit-address`](#keel-sign-deposit-address)
- [`keel sign transfer`](#keel-sign-transfer)
- [`keel sign order place`](#keel-sign-order-place)
- [`keel sign order cancel`](#keel-sign-order-cancel)
- [`keel sign offer create`](#keel-sign-offer-create)
- [`keel sign offer update`](#keel-sign-offer-update)
- [`keel sign offer pause`](#keel-sign-offer-pause)
- [`keel sign offer close`](#keel-sign-offer-close)
- [`keel sign trade start`](#keel-sign-trade-start)
- [`keel sign trade paid`](#keel-sign-trade-paid)
- [`keel sign trade release`](#keel-sign-trade-release)
- [`keel sign trade cancel`](#keel-sign-trade-cancel)
- [`keel sign trade dispute`](#keel-sign-trade-dispute)
- [`keel sign withdraw`](#keel-sign-withdraw)
- [`keel sign stake bond`](#keel-sign-stake-bond)
- [`keel sign stake unbond`](#keel-sign-stake-unbond)
- [`keel sign stake delegate`](#keel-sign-stake-delegate)
- [`keel sign stake undelegate`](#keel-sign-stake-undelegate)
- [`keel sign stake claim`](#keel-sign-stake-claim)
- [`keel sign stake unjail`](#keel-sign-stake-unjail)
- [`keel sign gov propose`](#keel-sign-gov-propose)
- [`keel sign gov vote`](#keel-sign-gov-vote)
- [`keel sign gov execute`](#keel-sign-gov-execute)
- [`keel sign custody register`](#keel-sign-custody-register)
- [`keel sign custody address`](#keel-sign-custody-address)
- [`keel sign custody withdraw`](#keel-sign-custody-withdraw)
- [`keel sign custody swap`](#keel-sign-custody-swap)
- [`keel sign custody withdraw-usdt`](#keel-sign-custody-withdraw-usdt)
- [`keel sign custody pay-out`](#keel-sign-custody-pay-out)
- [`keel sign custody hold-deposits`](#keel-sign-custody-hold-deposits)
- [`keel sign custody release`](#keel-sign-custody-release)
- [`keel sign custody transfer`](#keel-sign-custody-transfer)
- [`keel sign custody rotate`](#keel-sign-custody-rotate)
- [`keel sign custody cancel-rotation`](#keel-sign-custody-cancel-rotation)
- [`keel sign custody retire`](#keel-sign-custody-retire)
- [`keel sign session authorize`](#keel-sign-session-authorize)
- [`keel sign session revoke`](#keel-sign-session-revoke)
- [`keel sign house-quote`](#keel-sign-house-quote)
- [`keel sign buy-budget`](#keel-sign-buy-budget)
- [`keel sign lock-budget`](#keel-sign-lock-budget)
- [`keel sign unlock-budget`](#keel-sign-unlock-budget)
- [`keel sign buy-plan`](#keel-sign-buy-plan)
- [`keel sign set-plan-renewal`](#keel-sign-set-plan-renewal)
- [`keel sign client-profile`](#keel-sign-client-profile)
- [`keel sign lightning register`](#keel-sign-lightning-register)
- [`keel sign lightning fund`](#keel-sign-lightning-fund)
- [`keel sign lightning sweep`](#keel-sign-lightning-sweep)
- [`keel sign liquidity deposit`](#keel-sign-liquidity-deposit)
- [`keel sign liquidity withdraw`](#keel-sign-liquidity-withdraw)
- [`keel sign raw`](#keel-sign-raw)
- [`keel send deposit-address`](#keel-send-deposit-address)
- [`keel send transfer`](#keel-send-transfer)
- [`keel send order place`](#keel-send-order-place)
- [`keel send order cancel`](#keel-send-order-cancel)
- [`keel send offer create`](#keel-send-offer-create)
- [`keel send offer update`](#keel-send-offer-update)
- [`keel send offer pause`](#keel-send-offer-pause)
- [`keel send offer close`](#keel-send-offer-close)
- [`keel send trade start`](#keel-send-trade-start)
- [`keel send trade paid`](#keel-send-trade-paid)
- [`keel send trade release`](#keel-send-trade-release)
- [`keel send trade cancel`](#keel-send-trade-cancel)
- [`keel send trade dispute`](#keel-send-trade-dispute)
- [`keel send withdraw`](#keel-send-withdraw)
- [`keel send stake bond`](#keel-send-stake-bond)
- [`keel send stake unbond`](#keel-send-stake-unbond)
- [`keel send stake delegate`](#keel-send-stake-delegate)
- [`keel send stake undelegate`](#keel-send-stake-undelegate)
- [`keel send stake claim`](#keel-send-stake-claim)
- [`keel send stake unjail`](#keel-send-stake-unjail)
- [`keel send gov propose`](#keel-send-gov-propose)
- [`keel send gov vote`](#keel-send-gov-vote)
- [`keel send gov execute`](#keel-send-gov-execute)
- [`keel send custody register`](#keel-send-custody-register)
- [`keel send custody address`](#keel-send-custody-address)
- [`keel send custody withdraw`](#keel-send-custody-withdraw)
- [`keel send custody swap`](#keel-send-custody-swap)
- [`keel send custody withdraw-usdt`](#keel-send-custody-withdraw-usdt)
- [`keel send custody pay-out`](#keel-send-custody-pay-out)
- [`keel send custody hold-deposits`](#keel-send-custody-hold-deposits)
- [`keel send custody release`](#keel-send-custody-release)
- [`keel send custody transfer`](#keel-send-custody-transfer)
- [`keel send custody rotate`](#keel-send-custody-rotate)
- [`keel send custody cancel-rotation`](#keel-send-custody-cancel-rotation)
- [`keel send custody retire`](#keel-send-custody-retire)
- [`keel send session authorize`](#keel-send-session-authorize)
- [`keel send session revoke`](#keel-send-session-revoke)
- [`keel send house-quote`](#keel-send-house-quote)
- [`keel send buy-budget`](#keel-send-buy-budget)
- [`keel send lock-budget`](#keel-send-lock-budget)
- [`keel send unlock-budget`](#keel-send-unlock-budget)
- [`keel send buy-plan`](#keel-send-buy-plan)
- [`keel send set-plan-renewal`](#keel-send-set-plan-renewal)
- [`keel send client-profile`](#keel-send-client-profile)
- [`keel send lightning register`](#keel-send-lightning-register)
- [`keel send lightning fund`](#keel-send-lightning-fund)
- [`keel send lightning sweep`](#keel-send-lightning-sweep)
- [`keel send liquidity deposit`](#keel-send-liquidity-deposit)
- [`keel send liquidity withdraw`](#keel-send-liquidity-withdraw)
- [`keel send raw`](#keel-send-raw)
- [`keel ensure-capacity`](#keel-ensure-capacity)

### `keel genesis-from-export`

Build a genesis file from a ledger export (Phase 6 migration)

```
keel genesis-from-export --export balances.csv --addresses addresses.json --validators validators.json --reserves reserves.json --out genesis.json
```

```
Usage: keel genesis-from-export [OPTIONS] --export <EXPORT> --addresses <ADDRESSES> --validators <VALIDATORS> --out <OUT>

Options:
      --export <EXPORT>          CSV: customer_id,currency,account_type,balance
      --rpc <RPC>                Node RPC base URL [default: http://127.0.0.1:5000]
      --addresses <ADDRESSES>    JSON object: customer_id -> chain address (hex, 32 bytes)
      --chain-id <CHAIN_ID>      [default: 1]
      --reserves <RESERVES>      JSON object: chain asset -> amount held in the vault, e.g. {"ETH.USDT": "1000000"}
      --validators <VALIDATORS>  JSON array of {address, consensus_key, bond}
      --out <OUT>                
      --allocation <ALLOCATION>  JSON file with the KEEL allocation (keel_vm::genesis::Allocation); omitted = the tokenomics defaults with no team grants
      --no-allocation            Skip the KEEL allocation entirely (test networks)
      --merge-escrow             
      --skip-unmapped            
  -h, --help                     Print help
```

### `keel genesis-build`

Build a real-network genesis from public keys with the roles split (validators, observers, arbitrators, attesters, param admin, funds)

```
keel genesis-build --validator <consensus key>:<address>:1000000000000 --observer <address> --attester <address> --fund <address>:KEEL:5000000000 --out genesis.json
```

```
Usage: keel genesis-build [OPTIONS] --validator <VALIDATORS>

Options:
      --rpc <RPC>
          Node RPC base URL [default: http://127.0.0.1:5000]
      --validator <VALIDATORS>
          `<consensus key hex>:<account address hex>:<bond>`; repeat per validator
      --chain-id <CHAIN_ID>
          [default: 1]
      --observer <OBSERVERS>
          Observer (vault signer) account address; repeat per observer
      --observer-threshold <OBSERVER_THRESHOLD>
          Signatures needed to move the vault (defaults to 2/3 of the observers)
      --arbitrator <ARBITRATORS>
          
      --attester <ATTESTERS>
          
      --house-operator <HOUSE_OPERATOR>
          House-quote operator for system-owned pairs
      --fund <FUNDS>
          `<address hex>:<ASSET>:<amount in smallest units>`; repeat per credit
      --params-json <PARAMS_JSON>
          JSON object of `Params` overrides; `budget` merges field by field
      --back <BACKERS>
          `<observer>:<account>`: the bonded account that answers for an observer. What the observer is slashed for, that account is slashed for. Repeatable
      --btc-checkpoint <BTC_CHECKPOINT>
          A JSON file holding the Bitcoin header the light client starts from: `{"network","height","header","period_start_time"}`, as `infra/mainnet/btc-checkpoint.sh` writes it. With it deposits are credited from the first block and no checkpoint vote is needed
      --allocation <ALLOCATION>
          The KEEL allocation issued at genesis: `default` for the tokenomics split (25% treasury, 15% team, 10% liquidity issued; community and validators minted over time), or a JSON file of `keel_vm::genesis::Allocation`. Omitted: no allocation, so the treasury starts empty (a test network that only needs funded keys)
      --team <TEAM>
          A team grant, `<address hex>:<share of the team bucket in basis points>`; repeat per grantee. With `--allocation`. The shares may not pass 10,000; what they leave ungranted stays in a reserve that no action can move, so a real network grants all of it
      --out <OUT>
          Write the genesis here (stdout when omitted)
      --supply-out <SUPPLY_OUT>
          Write the supply statement of this genesis here: what is issued at the first block and to whom, every KEEL credit to an account, and what is left to be minted. It is what a network publishes beside its genesis so the launch supply is a number, not an estimate
  -h, --help
          Print help
```

### `keel load`

Load test: fund N accounts from devnet seeds, fire orders, measure

```
keel load --accounts 100 --per-account 200 --threads 16
```

```
Usage: keel load [OPTIONS]

Options:
      --accounts <ACCOUNTS>
          [default: 100]
      --rpc <RPC>
          Node RPC base URL [default: http://127.0.0.1:5000]
      --chain-id <CHAIN_ID>
          [default: 1]
      --per-account <PER_ACCOUNT>
          [default: 200]
      --threads <THREADS>
          [default: 16]
      --extra-rpc <EXTRA_RPC>
          Additional RPC base URLs to spread submissions over
      --funders <FUNDERS>
          Devnet seed accounts that hold genesis funds [default: 0,1,2,3]
      --latency-samples <LATENCY_SAMPLES>
          Sample size for receipt latency [default: 200]
  -h, --help
          Print help
```

### `keel keygen`

Generate a keypair (random, or deterministic from --seed as the devnet does)

```
keel keygen --out validator.key
```

```
Usage: keel keygen [OPTIONS]

Options:
      --rpc <RPC>            Node RPC base URL [default: http://127.0.0.1:5000]
      --seed <SEED>          
      --chain-id <CHAIN_ID>  [default: 1]
      --out <OUT>            Write the secret to this file, readable by its owner only, and print the address alone: the secret never reaches the terminal. The file is what `--secret-file` and `keel-node --key-file` take
  -h, --help                 Print help
```

### `keel address`

The address of a signing key, without printing the key: for a secret held in a file or in `KEEL_SECRET`

```
keel address --secret-file validator.key
```

```
Usage: keel address [OPTIONS]

Options:
      --rpc <RPC>                  Node RPC base URL [default: http://127.0.0.1:5000]
      --secret <SECRET>            The signer's secret, 64 hex. On the command line it is visible to every user of the machine in the process list while the command runs: prefer `--secret-file` or the `KEEL_SECRET` variable. `-` reads it from standard input
      --chain-id <CHAIN_ID>        [default: 1]
      --secret-file <SECRET_FILE>  A file holding the secret (64 hex), readable by its owner only, as `keel keygen --out` writes it
  -h, --help                       Print help
```

### `keel status`

Node status

```
keel status
```

```
Usage: keel status [OPTIONS]

Options:
      --rpc <RPC>            Node RPC base URL [default: http://127.0.0.1:5000]
      --chain-id <CHAIN_ID>  [default: 1]
  -h, --help                 Print help
```

### `keel account`

Account nonce, budget and balances

```
keel account <address>
```

```
Usage: keel account [OPTIONS] <ADDRESS>

Arguments:
  <ADDRESS>  

Options:
      --rpc <RPC>            Node RPC base URL [default: http://127.0.0.1:5000]
      --chain-id <CHAIN_ID>  [default: 1]
  -h, --help                 Print help
```

### `keel deposit-address`

An account's deposit address on an external chain (BTC, ETH, TRON, BSC, SOL), if it has requested one (`send deposit-address`)

```
keel deposit-address TRON <address>
```

```
Usage: keel deposit-address [OPTIONS] <CHAIN> <ADDRESS>

Arguments:
  <CHAIN>    
  <ADDRESS>  

Options:
      --rpc <RPC>            Node RPC base URL [default: http://127.0.0.1:5000]
      --chain-id <CHAIN_ID>  [default: 1]
  -h, --help                 Print help
```

### `keel book`

Order book levels

```
keel book BTC-USDT --depth 10
```

```
Usage: keel book [OPTIONS] [PAIR]

Arguments:
  [PAIR]  [default: BTC-USDT]

Options:
      --depth <DEPTH>        [default: 10]
      --rpc <RPC>            Node RPC base URL [default: http://127.0.0.1:5000]
      --chain-id <CHAIN_ID>  [default: 1]
  -h, --help                 Print help
```

### `keel receipt`

Receipt by tx id

```
keel receipt <tx id>
```

```
Usage: keel receipt [OPTIONS] <TX_ID>

Arguments:
  <TX_ID>  

Options:
      --rpc <RPC>            Node RPC base URL [default: http://127.0.0.1:5000]
      --chain-id <CHAIN_ID>  [default: 1]
  -h, --help                 Print help
```

### `keel sign deposit-address`

Ask the chain for a deposit address on an external chain (BTC, ETH, TRON, BSC, SOL)

```
keel sign deposit-address TRON
```

```
Usage: keel sign deposit-address [OPTIONS] <CHAIN>

Arguments:
  <CHAIN>  

Options:
      --rpc <RPC>            Node RPC base URL [default: http://127.0.0.1:5000]
      --chain-id <CHAIN_ID>  [default: 1]
  -h, --help                 Print help
```

### `keel sign transfer`

Send an asset from your spendable balance to another account. `--memo` is a note for people, not for matching

```
keel sign transfer <address> USDT 1000000
```

```
Usage: keel sign transfer [OPTIONS] <TO> <ASSET> <AMOUNT>

Arguments:
  <TO>      
  <ASSET>   
  <AMOUNT>  

Options:
      --memo <MEMO>          
      --rpc <RPC>            Node RPC base URL [default: http://127.0.0.1:5000]
      --chain-id <CHAIN_ID>  [default: 1]
  -h, --help                 Print help
```

### `keel sign order place`

Place a limit or market order on a pair of the order book

```
keel sign order place BTC-USDT sell --price 65000000000 --quantity 100000
```

```
Usage: keel sign order place [OPTIONS] <PAIR> <SIDE>

Arguments:
  <PAIR>  
  <SIDE>  

Options:
      --rpc <RPC>                    Node RPC base URL [default: http://127.0.0.1:5000]
      --type <TYPE>                  [default: limit]
      --chain-id <CHAIN_ID>          [default: 1]
      --price <PRICE>                
      --quantity <QUANTITY>          
      --quote-budget <QUOTE_BUDGET>  
      --client-id <CLIENT_ID>        
  -h, --help                         Print help
```

### `keel sign order cancel`

Cancel one of your open orders

```
keel sign order cancel 56
```

```
Usage: keel sign order cancel [OPTIONS] <ORDER_ID>

Arguments:
  <ORDER_ID>  

Options:
      --rpc <RPC>            Node RPC base URL [default: http://127.0.0.1:5000]
      --chain-id <CHAIN_ID>  [default: 1]
  -h, --help                 Print help
```

### `keel sign offer create`

Create from an OfferSpec JSON file or inline JSON

```
keel sign offer create '{"side":"sell","asset":"KEEL","fiat_currency":"EUR","payment_method":"SEPA","margin_bps":100,"fixed_price":null,"min_amount":1000000,"max_amount":100000000,"payment_window_secs":1800,"country":null,"min_tier":0,"terms":"Bank transfer in your own name.","instructions_hash":"<64 hex>"}'
```

```
Usage: keel sign offer create [OPTIONS] <SPEC>

Arguments:
  <SPEC>  

Options:
      --rpc <RPC>            Node RPC base URL [default: http://127.0.0.1:5000]
      --chain-id <CHAIN_ID>  [default: 1]
  -h, --help                 Print help
```

### `keel sign offer update`

Replace the terms of one of your offers

```
keel sign offer update 12 '{"side":"sell","asset":"KEEL","fiat_currency":"EUR","payment_method":"SEPA","margin_bps":100,"fixed_price":null,"min_amount":1000000,"max_amount":100000000,"payment_window_secs":1800,"country":null,"min_tier":0,"terms":"Bank transfer in your own name.","instructions_hash":"<64 hex>"}'
```

```
Usage: keel sign offer update [OPTIONS] <OFFER_ID> <SPEC>

Arguments:
  <OFFER_ID>  
  <SPEC>      

Options:
      --rpc <RPC>            Node RPC base URL [default: http://127.0.0.1:5000]
      --chain-id <CHAIN_ID>  [default: 1]
  -h, --help                 Print help
```

### `keel sign offer pause`

Pause or resume one of your offers

```
keel sign offer pause 12
```

```
Usage: keel sign offer pause [OPTIONS] <OFFER_ID>

Arguments:
  <OFFER_ID>  

Options:
      --resume               
      --rpc <RPC>            Node RPC base URL [default: http://127.0.0.1:5000]
      --chain-id <CHAIN_ID>  [default: 1]
  -h, --help                 Print help
```

### `keel sign offer close`

Close one of your offers; its KEEL deposit comes back

```
keel sign offer close 12
```

```
Usage: keel sign offer close [OPTIONS] <OFFER_ID>

Arguments:
  <OFFER_ID>  

Options:
      --rpc <RPC>            Node RPC base URL [default: http://127.0.0.1:5000]
      --chain-id <CHAIN_ID>  [default: 1]
  -h, --help                 Print help
```

### `keel sign trade start`

Take an offer: the seller's coins move into escrow and the payment window starts

```
keel sign trade start 12 1000000 95000 --instructions-hash <64 hex>
```

```
Usage: keel sign trade start [OPTIONS] <OFFER_ID> <AMOUNT> <FIAT_AMOUNT>

Arguments:
  <OFFER_ID>     
  <AMOUNT>       
  <FIAT_AMOUNT>  

Options:
      --instructions-hash <INSTRUCTIONS_HASH>  
      --rpc <RPC>                              Node RPC base URL [default: http://127.0.0.1:5000]
      --chain-id <CHAIN_ID>                    [default: 1]
  -h, --help                                   Print help
```

### `keel sign trade paid`

Buyer: say the fiat payment was sent

```
keel sign trade paid 34 --proof-hash <64 hex>
```

```
Usage: keel sign trade paid [OPTIONS] <TRADE_ID>

Arguments:
  <TRADE_ID>  

Options:
      --proof-hash <PROOF_HASH>  
      --rpc <RPC>                Node RPC base URL [default: http://127.0.0.1:5000]
      --chain-id <CHAIN_ID>      [default: 1]
  -h, --help                     Print help
```

### `keel sign trade release`

Seller: release the escrow to the buyer

```
keel sign trade release 34
```

```
Usage: keel sign trade release [OPTIONS] <TRADE_ID>

Arguments:
  <TRADE_ID>  

Options:
      --rpc <RPC>            Node RPC base URL [default: http://127.0.0.1:5000]
      --chain-id <CHAIN_ID>  [default: 1]
  -h, --help                 Print help
```

### `keel sign trade cancel`

Cancel a trade: the buyer before paying, or anyone once the payment window has passed unpaid

```
keel sign trade cancel 34
```

```
Usage: keel sign trade cancel [OPTIONS] <TRADE_ID>

Arguments:
  <TRADE_ID>  

Options:
      --rpc <RPC>            Node RPC base URL [default: http://127.0.0.1:5000]
      --chain-id <CHAIN_ID>  [default: 1]
  -h, --help                 Print help
```

### `keel sign trade dispute`

Open a dispute on a paid trade, for its arbitrator to rule on

```
keel sign trade dispute 34 <64 hex>
```

```
Usage: keel sign trade dispute [OPTIONS] <TRADE_ID> <EVIDENCE_HASH>

Arguments:
  <TRADE_ID>       
  <EVIDENCE_HASH>  

Options:
      --rpc <RPC>            Node RPC base URL [default: http://127.0.0.1:5000]
      --chain-id <CHAIN_ID>  [default: 1]
  -h, --help                 Print help
```

### `keel sign withdraw`

Withdraw from your spendable balance to an address on the asset's own network, through the network vault

```
keel sign withdraw TRON.USDT <tron address> 1000000
```

```
Usage: keel sign withdraw [OPTIONS] <ASSET> <TO> <AMOUNT>

Arguments:
  <ASSET>   
  <TO>      
  <AMOUNT>  

Options:
      --rpc <RPC>            Node RPC base URL [default: http://127.0.0.1:5000]
      --chain-id <CHAIN_ID>  [default: 1]
  -h, --help                 Print help
```

### `keel sign stake bond`

Lock KEEL as the bond of a role: validator, observer or arbitrator

```
keel sign stake bond validator 1000000000000 --consensus-key <consensus key>
```

```
Usage: keel sign stake bond [OPTIONS] <ROLE> <AMOUNT>

Arguments:
  <ROLE>    
  <AMOUNT>  

Options:
      --consensus-key <CONSENSUS_KEY>  
      --rpc <RPC>                      Node RPC base URL [default: http://127.0.0.1:5000]
      --chain-id <CHAIN_ID>            [default: 1]
  -h, --help                           Print help
```

### `keel sign stake unbond`

Start returning a bond; it arrives after the unbonding period

```
keel sign stake unbond validator 1000000
```

```
Usage: keel sign stake unbond [OPTIONS] <ROLE> <AMOUNT>

Arguments:
  <ROLE>    
  <AMOUNT>  

Options:
      --rpc <RPC>            Node RPC base URL [default: http://127.0.0.1:5000]
      --chain-id <CHAIN_ID>  [default: 1]
  -h, --help                 Print help
```

### `keel sign stake delegate`

Delegate KEEL to a validator: it adds to that validator's power and voting weight, and earns you a share of its rewards

```
keel sign stake delegate <validator address> 1000000
```

```
Usage: keel sign stake delegate [OPTIONS] <VALIDATOR> <AMOUNT>

Arguments:
  <VALIDATOR>  
  <AMOUNT>     

Options:
      --rpc <RPC>            Node RPC base URL [default: http://127.0.0.1:5000]
      --chain-id <CHAIN_ID>  [default: 1]
  -h, --help                 Print help
```

### `keel sign stake undelegate`

Withdraw a delegation; it arrives after the unbonding period

```
keel sign stake undelegate <validator address> 1000000
```

```
Usage: keel sign stake undelegate [OPTIONS] <VALIDATOR> <AMOUNT>

Arguments:
  <VALIDATOR>  
  <AMOUNT>     

Options:
      --rpc <RPC>            Node RPC base URL [default: http://127.0.0.1:5000]
      --chain-id <CHAIN_ID>  [default: 1]
  -h, --help                 Print help
```

### `keel sign stake claim`

Claim the staking rewards you have accrued

```
keel sign stake claim
```

```
Usage: keel sign stake claim [OPTIONS]

Options:
      --rpc <RPC>            Node RPC base URL [default: http://127.0.0.1:5000]
      --chain-id <CHAIN_ID>  [default: 1]
  -h, --help                 Print help
```

### `keel sign stake unjail`

Return a jailed validator to the candidate set once its jail term is over

```
keel sign stake unjail
```

```
Usage: keel sign stake unjail [OPTIONS]

Options:
      --rpc <RPC>            Node RPC base URL [default: http://127.0.0.1:5000]
      --chain-id <CHAIN_ID>  [default: 1]
  -h, --help                 Print help
```

### `keel sign gov propose`

Propose: kind is a ProposalKind JSON (file or inline)

```
keel sign gov propose "Pay the audit" '{"TreasurySpend":{"to":"<address>","asset":"USDT","amount":1000000}}' --description "Invoice 14, paid on delivery."
```

```
Usage: keel sign gov propose [OPTIONS] <TITLE> <KIND>

Arguments:
  <TITLE>  
  <KIND>   

Options:
      --description <DESCRIPTION>  [default: ""]
      --rpc <RPC>                  Node RPC base URL [default: http://127.0.0.1:5000]
      --chain-id <CHAIN_ID>        [default: 1]
  -h, --help                       Print help
```

### `keel sign gov vote`

Vote on an open proposal with your bonded KEEL: Yes, No, Abstain or Veto. A later vote replaces an earlier one

```
keel sign gov vote 7 Yes
```

```
Usage: keel sign gov vote [OPTIONS] <PROPOSAL_ID> <CHOICE>

Arguments:
  <PROPOSAL_ID>  
  <CHOICE>       

Options:
      --rpc <RPC>            Node RPC base URL [default: http://127.0.0.1:5000]
      --chain-id <CHAIN_ID>  [default: 1]
  -h, --help                 Print help
```

### `keel sign gov execute`

Execute a proposal that passed, once its timelock is over. Anyone may

```
keel sign gov execute 7
```

```
Usage: keel sign gov execute [OPTIONS] <PROPOSAL_ID>

Arguments:
  <PROPOSAL_ID>  

Options:
      --rpc <RPC>            Node RPC base URL [default: http://127.0.0.1:5000]
      --chain-id <CHAIN_ID>  [default: 1]
  -h, --help                 Print help
```

### `keel sign custody register`

Register (or rotate, with a higher epoch) this client's vault on a chain: the vault's compressed public key, its chain code and the URL of the client's signer

```
keel sign custody register TRON --public-key <33-byte key hex> --chain-code <64 hex> --signer-url https://signer.example.com
```

```
Usage: keel sign custody register [OPTIONS] --public-key <PUBLIC_KEY> --chain-code <CHAIN_CODE> --signer-url <SIGNER_URL> <CHAIN>

Arguments:
  <CHAIN>  

Options:
      --epoch <EPOCH>            [default: 1]
      --rpc <RPC>                Node RPC base URL [default: http://127.0.0.1:5000]
      --chain-id <CHAIN_ID>      [default: 1]
      --public-key <PUBLIC_KEY>  
      --chain-code <CHAIN_CODE>  
      --signer-url <SIGNER_URL>  
  -h, --help                     Print help
```

### `keel sign custody address`

Ask for a deposit address inside a client's vault: the signer's own, or with `--owner` (signed by the custodian) one of the accounts it attested

```
keel sign custody address TRON <client address> --owner <user address>
```

```
Usage: keel sign custody address [OPTIONS] <CHAIN> <CUSTODIAN>

Arguments:
  <CHAIN>      
  <CUSTODIAN>  

Options:
      --owner <OWNER>        
      --rpc <RPC>            Node RPC base URL [default: http://127.0.0.1:5000]
      --chain-id <CHAIN_ID>  [default: 1]
  -h, --help                 Print help
```

### `keel sign custody withdraw`

Withdraw a custody balance through the custodian's vault

```
keel sign custody withdraw TRON.TRX <tron address> 1000000
```

```
Usage: keel sign custody withdraw [OPTIONS] <ASSET> <TO> <AMOUNT>

Arguments:
  <ASSET>   
  <TO>      
  <AMOUNT>  

Options:
      --rpc <RPC>            Node RPC base URL [default: http://127.0.0.1:5000]
      --chain-id <CHAIN_ID>  [default: 1]
  -h, --help                 Print help
```

### `keel sign custody swap`

Swap a balance between this custody and the network vault against the custodian's floats: `--to deposit` enters the chain's market, `--to custody` leaves it. No coins move on any external chain

```
keel sign custody swap USDT 1000000 --to deposit --on-behalf-of <user address>
```

```
Usage: keel sign custody swap [OPTIONS] --to <TO> <ASSET> <AMOUNT>

Arguments:
  <ASSET>   
  <AMOUNT>  

Options:
      --rpc <RPC>                    Node RPC base URL [default: http://127.0.0.1:5000]
      --to <TO>                      
      --chain-id <CHAIN_ID>          [default: 1]
      --on-behalf-of <ON_BEHALF_OF>  The custodian signs for one of the accounts in its custody
  -h, --help                         Print help
```

### `keel sign custody withdraw-usdt`

Withdraw unified USDT from this custody on one network: `via` is that network's USDT (TRON.USDT, BSC.USDT, ETH.USDT), paid out of the custodian's own vault there. `amount` is in USDT units

```
keel sign custody withdraw-usdt TRON.USDT <tron address> 1000000
```

```
Usage: keel sign custody withdraw-usdt [OPTIONS] <VIA> <TO> <AMOUNT>

Arguments:
  <VIA>     
  <TO>      
  <AMOUNT>  

Options:
      --rpc <RPC>            Node RPC base URL [default: http://127.0.0.1:5000]
      --chain-id <CHAIN_ID>  [default: 1]
  -h, --help                 Print help
```

### `keel sign custody pay-out`

Pay out of an account in your custody, signed by you as its custodian (or by a key with the `client-payouts` scope). For USDT, `--via` names the network's USDT to pay on

```
keel sign custody pay-out <user address> USDT <tron address> 1000000 --via TRON.USDT --fee <fee account address>=50000
```

```
Usage: keel sign custody pay-out [OPTIONS] <OWNER> <ASSET> <TO> <AMOUNT>

Arguments:
  <OWNER>   
  <ASSET>   
  <TO>      
  <AMOUNT>  

Options:
      --rpc <RPC>            Node RPC base URL [default: http://127.0.0.1:5000]
      --via <VIA>            
      --chain-id <CHAIN_ID>  [default: 1]
      --fee <FEE>            Your own fee on top, as `<address>=<amount>`, paid to an account in your custody in the same posting
  -h, --help                 Print help
```

### `keel sign custody hold-deposits`

Credit deposits to your users on hold (`on`) until you release them, or straight to their balance (`off`)

```
keel sign custody hold-deposits on
```

```
Usage: keel sign custody hold-deposits [OPTIONS] <MODE>

Arguments:
  <MODE>  

Options:
      --rpc <RPC>            Node RPC base URL [default: http://127.0.0.1:5000]
      --chain-id <CHAIN_ID>  [default: 1]
  -h, --help                 Print help
```

### `keel sign custody release`

Release a held deposit of `owner`: to the owner, or with `--to` to another account in your custody

```
keel sign custody release <user address> USDT 1000000
```

```
Usage: keel sign custody release [OPTIONS] <OWNER> <ASSET> <AMOUNT>

Arguments:
  <OWNER>   
  <ASSET>   
  <AMOUNT>  

Options:
      --rpc <RPC>            Node RPC base URL [default: http://127.0.0.1:5000]
      --to <TO>              
      --chain-id <CHAIN_ID>  [default: 1]
  -h, --help                 Print help
```

### `keel sign custody transfer`

Move a custody balance to other accounts of the same client (its escrow account, the buyer, a fee account). No coins move. Several `--to` are one posting: all of them happen or none

```
keel sign custody transfer USDT --to <buyer address>=1000000 --on-behalf-of <seller address> --memo trade-34
```

```
Usage: keel sign custody transfer [OPTIONS] --to <TO> <ASSET>

Arguments:
  <ASSET>  

Options:
      --rpc <RPC>                    Node RPC base URL [default: http://127.0.0.1:5000]
      --to <TO>                      A payment as `<address>=<amount>`; repeat for more legs. As `<from>:<address>=<amount>` the leg is paid from another account of the same custodian, which only the custodian signs
      --chain-id <CHAIN_ID>          [default: 1]
      --on-behalf-of <ON_BEHALF_OF>  The custodian signs for one of the accounts in its custody
      --memo <MEMO>                  Your own reference, echoed in the event
  -h, --help                         Print help
```

### `keel sign custody rotate`

Rotate this client's vault on a chain to a fresh key of its own: the new key, its chain code and the URL of the signer serving it (the old signer keeps serving the draining generation)

```
keel sign custody rotate TRON --public-key <33-byte key hex> --chain-code <64 hex> --signer-url https://signer-2.example.com
```

```
Usage: keel sign custody rotate [OPTIONS] --public-key <PUBLIC_KEY> --chain-code <CHAIN_CODE> --signer-url <SIGNER_URL> <CHAIN>

Arguments:
  <CHAIN>  

Options:
      --public-key <PUBLIC_KEY>    
      --rpc <RPC>                  Node RPC base URL [default: http://127.0.0.1:5000]
      --chain-code <CHAIN_CODE>    
      --chain-id <CHAIN_ID>        [default: 1]
      --signer-url <SIGNER_URL>    
      --activate-at <ACTIVATE_AT>  Activate at this height instead of at once
  -h, --help                       Print help
```

### `keel sign custody cancel-rotation`

Drop a scheduled rotation before it activates

```
keel sign custody cancel-rotation TRON
```

```
Usage: keel sign custody cancel-rotation [OPTIONS] <CHAIN>

Arguments:
  <CHAIN>  

Options:
      --rpc <RPC>            Node RPC base URL [default: http://127.0.0.1:5000]
      --chain-id <CHAIN_ID>  [default: 1]
  -h, --help                 Print help
```

### `keel sign custody retire`

Retire a draining generation once its grace is over (the custodian itself, or an observer reporting it empty)

```
keel sign custody retire TRON <client address> 1
```

```
Usage: keel sign custody retire [OPTIONS] <CHAIN> <CUSTODIAN> <GEN>

Arguments:
  <CHAIN>      
  <CUSTODIAN>  
  <GEN>        

Options:
      --rpc <RPC>            Node RPC base URL [default: http://127.0.0.1:5000]
      --chain-id <CHAIN_ID>  [default: 1]
  -h, --help                 Print help
```

### `keel sign session authorize`

Let `key` sign for this account within `--scope`: `markets`, `p2p`, `client-ops` (a client's service: attestations, custody addresses, transfers and swaps), `client-payouts` (payouts from the accounts in its custody), or a sum of their bits

```
keel sign session authorize <session key address> --scope client-ops --expires-in-secs 2505600
```

```
Usage: keel sign session authorize [OPTIONS] --scope <SCOPE> <KEY>

Arguments:
  <KEY>  

Options:
      --rpc <RPC>
          Node RPC base URL [default: http://127.0.0.1:5000]
      --scope <SCOPE>
          
      --chain-id <CHAIN_ID>
          [default: 1]
      --expires-in-secs <EXPIRES_IN_SECS>
          Seconds from now until the key stops working (the chain caps it at `sessions.max_secs`, 30 days by default) [default: 2505600]
  -h, --help
          Print help
```

### `keel sign session revoke`

Stop `key` from signing for this account

```
keel sign session revoke <session key address>
```

```
Usage: keel sign session revoke [OPTIONS] <KEY>

Arguments:
  <KEY>  

Options:
      --rpc <RPC>            Node RPC base URL [default: http://127.0.0.1:5000]
      --chain-id <CHAIN_ID>  [default: 1]
  -h, --help                 Print help
```

### `keel sign house-quote`

Quote both sides of a pair for the house market maker (the account governance named as house operator)

```
keel sign house-quote BTC-USDT --bid 100000@64900000000 --ask 100000@65100000000 --valid-until 120000
```

```
Usage: keel sign house-quote [OPTIONS] --valid-until <VALID_UNTIL> <PAIR>

Arguments:
  <PAIR>  

Options:
      --bid <BID>                  
      --rpc <RPC>                  Node RPC base URL [default: http://127.0.0.1:5000]
      --ask <ASK>                  
      --chain-id <CHAIN_ID>        [default: 1]
      --valid-until <VALID_UNTIL>  
  -h, --help                       Print help
```

### `keel sign buy-budget`

Buy extra action capacity for today with KEEL

```
keel sign buy-budget 500
```

```
Usage: keel sign buy-budget [OPTIONS] <ACTIONS>

Arguments:
  <ACTIONS>  

Options:
      --rpc <RPC>            Node RPC base URL [default: http://127.0.0.1:5000]
      --chain-id <CHAIN_ID>  [default: 1]
  -h, --help                 Print help
```

### `keel sign lock-budget`

Lock KEEL (in orcas) for action capacity; the first lock of an address is free when it locks at least `budget.free_lock_min_keel`

```
keel sign lock-budget 100000000
```

```
Usage: keel sign lock-budget [OPTIONS] <AMOUNT>

Arguments:
  <AMOUNT>  

Options:
      --rpc <RPC>            Node RPC base URL [default: http://127.0.0.1:5000]
      --chain-id <CHAIN_ID>  [default: 1]
  -h, --help                 Print help
```

### `keel sign unlock-budget`

Start returning locked KEEL (in orcas); it arrives after `budget.unlock_delay_secs`

```
keel sign unlock-budget 100000000
```

```
Usage: keel sign unlock-budget [OPTIONS] <AMOUNT>

Arguments:
  <AMOUNT>  

Options:
      --rpc <RPC>            Node RPC base URL [default: http://127.0.0.1:5000]
      --chain-id <CHAIN_ID>  [default: 1]
  -h, --help                 Print help
```

### `keel sign buy-plan`

A client buys a plan period at this tier (1-based), starting now. Its account must have the tier's KEEL locked and hold the fee in the stable asset. A higher tier than the running one upgrades

```
keel sign buy-plan 1
```

```
Usage: keel sign buy-plan [OPTIONS] <TIER>

Arguments:
  <TIER>  

Options:
      --rpc <RPC>            Node RPC base URL [default: http://127.0.0.1:5000]
      --chain-id <CHAIN_ID>  [default: 1]
  -h, --help                 Print help
```

### `keel sign set-plan-renewal`

The tier a client's plan renews at when its period ends; 0 stops renewal

```
keel sign set-plan-renewal 1
```

```
Usage: keel sign set-plan-renewal [OPTIONS] <TIER>

Arguments:
  <TIER>  

Options:
      --rpc <RPC>            Node RPC base URL [default: http://127.0.0.1:5000]
      --chain-id <CHAIN_ID>  [default: 1]
  -h, --help                 Print help
```

### `keel sign client-profile`

A client's public profile: the name it is listed under, which no other client may hold, its website and a logo. The website shows as verified once `https://<website>/.well-known/keel.txt` contains the client's address

```
keel sign client-profile --name "Acme Exchange" --website acme.example --logo https://acme.example/logo.png
```

```
Usage: keel sign client-profile [OPTIONS] --name <NAME>

Options:
      --name <NAME>          
      --rpc <RPC>            Node RPC base URL [default: http://127.0.0.1:5000]
      --chain-id <CHAIN_ID>  [default: 1]
      --website <WEBSITE>    Host name only, such as exchange.example [default: ""]
      --logo <LOGO>          An https:// link to an image [default: ""]
  -h, --help                 Print help
```

### `keel sign lightning register`

Register the observer's LND identity pubkey (33-byte hex)

```
keel sign lightning register <lightning node id>
```

```
Usage: keel sign lightning register [OPTIONS] <NODE_ID>

Arguments:
  <NODE_ID>  

Options:
      --rpc <RPC>            Node RPC base URL [default: http://127.0.0.1:5000]
      --chain-id <CHAIN_ID>  [default: 1]
  -h, --help                 Print help
```

### `keel sign lightning fund`

Move vault BTC into this observer's pool: an outbound to `to` (sats)

```
keel sign lightning fund 1000000 <observer address>
```

```
Usage: keel sign lightning fund [OPTIONS] <AMOUNT> <TO>

Arguments:
  <AMOUNT>  
  <TO>      

Options:
      --rpc <RPC>            Node RPC base URL [default: http://127.0.0.1:5000]
      --chain-id <CHAIN_ID>  [default: 1]
  -h, --help                 Print help
```

### `keel sign lightning sweep`

Announce the on-chain tx returning `amount` sats from the pool to the vault

```
keel sign lightning sweep <bitcoin tx id> 1000000
```

```
Usage: keel sign lightning sweep [OPTIONS] <TX_HASH> <AMOUNT>

Arguments:
  <TX_HASH>  
  <AMOUNT>   

Options:
      --rpc <RPC>            Node RPC base URL [default: http://127.0.0.1:5000]
      --chain-id <CHAIN_ID>  [default: 1]
  -h, --help                 Print help
```

### `keel sign liquidity deposit`

Fund the pool with `amount` (smallest units) of `asset`; mints shares

```
keel sign liquidity deposit USDT 1000000000
```

```
Usage: keel sign liquidity deposit [OPTIONS] <ASSET> <AMOUNT>

Arguments:
  <ASSET>   
  <AMOUNT>  

Options:
      --rpc <RPC>            Node RPC base URL [default: http://127.0.0.1:5000]
      --chain-id <CHAIN_ID>  [default: 1]
  -h, --help                 Print help
```

### `keel sign liquidity withdraw`

Burn `shares`; the pro-rata slice of every pool asset is released after the withdraw delay

```
keel sign liquidity withdraw 1000000
```

```
Usage: keel sign liquidity withdraw [OPTIONS] <SHARES>

Arguments:
  <SHARES>  

Options:
      --rpc <RPC>            Node RPC base URL [default: http://127.0.0.1:5000]
      --chain-id <CHAIN_ID>  [default: 1]
  -h, --help                 Print help
```

### `keel sign raw`

Raw action JSON (keel_actions::Action serde form)

```
keel sign raw '{"Transfer":{"to":"<address>","asset":"USDT","amount":1000000}}'
```

```
Usage: keel sign raw [OPTIONS] <JSON>

Arguments:
  <JSON>  

Options:
      --rpc <RPC>            Node RPC base URL [default: http://127.0.0.1:5000]
      --chain-id <CHAIN_ID>  [default: 1]
  -h, --help                 Print help
```

### `keel send deposit-address`

Ask the chain for a deposit address on an external chain (BTC, ETH, TRON, BSC, SOL)

```
keel send deposit-address TRON
```

```
Usage: keel send deposit-address [OPTIONS] <CHAIN>

Arguments:
  <CHAIN>  

Options:
      --rpc <RPC>            Node RPC base URL [default: http://127.0.0.1:5000]
      --chain-id <CHAIN_ID>  [default: 1]
  -h, --help                 Print help
```

### `keel send transfer`

Send an asset from your spendable balance to another account. `--memo` is a note for people, not for matching

```
keel send transfer <address> USDT 1000000
```

```
Usage: keel send transfer [OPTIONS] <TO> <ASSET> <AMOUNT>

Arguments:
  <TO>      
  <ASSET>   
  <AMOUNT>  

Options:
      --memo <MEMO>          
      --rpc <RPC>            Node RPC base URL [default: http://127.0.0.1:5000]
      --chain-id <CHAIN_ID>  [default: 1]
  -h, --help                 Print help
```

### `keel send order place`

Place a limit or market order on a pair of the order book

```
keel send order place BTC-USDT sell --price 65000000000 --quantity 100000
```

```
Usage: keel send order place [OPTIONS] <PAIR> <SIDE>

Arguments:
  <PAIR>  
  <SIDE>  

Options:
      --rpc <RPC>                    Node RPC base URL [default: http://127.0.0.1:5000]
      --type <TYPE>                  [default: limit]
      --chain-id <CHAIN_ID>          [default: 1]
      --price <PRICE>                
      --quantity <QUANTITY>          
      --quote-budget <QUOTE_BUDGET>  
      --client-id <CLIENT_ID>        
  -h, --help                         Print help
```

### `keel send order cancel`

Cancel one of your open orders

```
keel send order cancel 56
```

```
Usage: keel send order cancel [OPTIONS] <ORDER_ID>

Arguments:
  <ORDER_ID>  

Options:
      --rpc <RPC>            Node RPC base URL [default: http://127.0.0.1:5000]
      --chain-id <CHAIN_ID>  [default: 1]
  -h, --help                 Print help
```

### `keel send offer create`

Create from an OfferSpec JSON file or inline JSON

```
keel send offer create '{"side":"sell","asset":"KEEL","fiat_currency":"EUR","payment_method":"SEPA","margin_bps":100,"fixed_price":null,"min_amount":1000000,"max_amount":100000000,"payment_window_secs":1800,"country":null,"min_tier":0,"terms":"Bank transfer in your own name.","instructions_hash":"<64 hex>"}'
```

```
Usage: keel send offer create [OPTIONS] <SPEC>

Arguments:
  <SPEC>  

Options:
      --rpc <RPC>            Node RPC base URL [default: http://127.0.0.1:5000]
      --chain-id <CHAIN_ID>  [default: 1]
  -h, --help                 Print help
```

### `keel send offer update`

Replace the terms of one of your offers

```
keel send offer update 12 '{"side":"sell","asset":"KEEL","fiat_currency":"EUR","payment_method":"SEPA","margin_bps":100,"fixed_price":null,"min_amount":1000000,"max_amount":100000000,"payment_window_secs":1800,"country":null,"min_tier":0,"terms":"Bank transfer in your own name.","instructions_hash":"<64 hex>"}'
```

```
Usage: keel send offer update [OPTIONS] <OFFER_ID> <SPEC>

Arguments:
  <OFFER_ID>  
  <SPEC>      

Options:
      --rpc <RPC>            Node RPC base URL [default: http://127.0.0.1:5000]
      --chain-id <CHAIN_ID>  [default: 1]
  -h, --help                 Print help
```

### `keel send offer pause`

Pause or resume one of your offers

```
keel send offer pause 12
```

```
Usage: keel send offer pause [OPTIONS] <OFFER_ID>

Arguments:
  <OFFER_ID>  

Options:
      --resume               
      --rpc <RPC>            Node RPC base URL [default: http://127.0.0.1:5000]
      --chain-id <CHAIN_ID>  [default: 1]
  -h, --help                 Print help
```

### `keel send offer close`

Close one of your offers; its KEEL deposit comes back

```
keel send offer close 12
```

```
Usage: keel send offer close [OPTIONS] <OFFER_ID>

Arguments:
  <OFFER_ID>  

Options:
      --rpc <RPC>            Node RPC base URL [default: http://127.0.0.1:5000]
      --chain-id <CHAIN_ID>  [default: 1]
  -h, --help                 Print help
```

### `keel send trade start`

Take an offer: the seller's coins move into escrow and the payment window starts

```
keel send trade start 12 1000000 95000 --instructions-hash <64 hex>
```

```
Usage: keel send trade start [OPTIONS] <OFFER_ID> <AMOUNT> <FIAT_AMOUNT>

Arguments:
  <OFFER_ID>     
  <AMOUNT>       
  <FIAT_AMOUNT>  

Options:
      --instructions-hash <INSTRUCTIONS_HASH>  
      --rpc <RPC>                              Node RPC base URL [default: http://127.0.0.1:5000]
      --chain-id <CHAIN_ID>                    [default: 1]
  -h, --help                                   Print help
```

### `keel send trade paid`

Buyer: say the fiat payment was sent

```
keel send trade paid 34 --proof-hash <64 hex>
```

```
Usage: keel send trade paid [OPTIONS] <TRADE_ID>

Arguments:
  <TRADE_ID>  

Options:
      --proof-hash <PROOF_HASH>  
      --rpc <RPC>                Node RPC base URL [default: http://127.0.0.1:5000]
      --chain-id <CHAIN_ID>      [default: 1]
  -h, --help                     Print help
```

### `keel send trade release`

Seller: release the escrow to the buyer

```
keel send trade release 34
```

```
Usage: keel send trade release [OPTIONS] <TRADE_ID>

Arguments:
  <TRADE_ID>  

Options:
      --rpc <RPC>            Node RPC base URL [default: http://127.0.0.1:5000]
      --chain-id <CHAIN_ID>  [default: 1]
  -h, --help                 Print help
```

### `keel send trade cancel`

Cancel a trade: the buyer before paying, or anyone once the payment window has passed unpaid

```
keel send trade cancel 34
```

```
Usage: keel send trade cancel [OPTIONS] <TRADE_ID>

Arguments:
  <TRADE_ID>  

Options:
      --rpc <RPC>            Node RPC base URL [default: http://127.0.0.1:5000]
      --chain-id <CHAIN_ID>  [default: 1]
  -h, --help                 Print help
```

### `keel send trade dispute`

Open a dispute on a paid trade, for its arbitrator to rule on

```
keel send trade dispute 34 <64 hex>
```

```
Usage: keel send trade dispute [OPTIONS] <TRADE_ID> <EVIDENCE_HASH>

Arguments:
  <TRADE_ID>       
  <EVIDENCE_HASH>  

Options:
      --rpc <RPC>            Node RPC base URL [default: http://127.0.0.1:5000]
      --chain-id <CHAIN_ID>  [default: 1]
  -h, --help                 Print help
```

### `keel send withdraw`

Withdraw from your spendable balance to an address on the asset's own network, through the network vault

```
keel send withdraw TRON.USDT <tron address> 1000000
```

```
Usage: keel send withdraw [OPTIONS] <ASSET> <TO> <AMOUNT>

Arguments:
  <ASSET>   
  <TO>      
  <AMOUNT>  

Options:
      --rpc <RPC>            Node RPC base URL [default: http://127.0.0.1:5000]
      --chain-id <CHAIN_ID>  [default: 1]
  -h, --help                 Print help
```

### `keel send stake bond`

Lock KEEL as the bond of a role: validator, observer or arbitrator

```
keel send stake bond validator 1000000000000 --consensus-key <consensus key>
```

```
Usage: keel send stake bond [OPTIONS] <ROLE> <AMOUNT>

Arguments:
  <ROLE>    
  <AMOUNT>  

Options:
      --consensus-key <CONSENSUS_KEY>  
      --rpc <RPC>                      Node RPC base URL [default: http://127.0.0.1:5000]
      --chain-id <CHAIN_ID>            [default: 1]
  -h, --help                           Print help
```

### `keel send stake unbond`

Start returning a bond; it arrives after the unbonding period

```
keel send stake unbond validator 1000000
```

```
Usage: keel send stake unbond [OPTIONS] <ROLE> <AMOUNT>

Arguments:
  <ROLE>    
  <AMOUNT>  

Options:
      --rpc <RPC>            Node RPC base URL [default: http://127.0.0.1:5000]
      --chain-id <CHAIN_ID>  [default: 1]
  -h, --help                 Print help
```

### `keel send stake delegate`

Delegate KEEL to a validator: it adds to that validator's power and voting weight, and earns you a share of its rewards

```
keel send stake delegate <validator address> 1000000
```

```
Usage: keel send stake delegate [OPTIONS] <VALIDATOR> <AMOUNT>

Arguments:
  <VALIDATOR>  
  <AMOUNT>     

Options:
      --rpc <RPC>            Node RPC base URL [default: http://127.0.0.1:5000]
      --chain-id <CHAIN_ID>  [default: 1]
  -h, --help                 Print help
```

### `keel send stake undelegate`

Withdraw a delegation; it arrives after the unbonding period

```
keel send stake undelegate <validator address> 1000000
```

```
Usage: keel send stake undelegate [OPTIONS] <VALIDATOR> <AMOUNT>

Arguments:
  <VALIDATOR>  
  <AMOUNT>     

Options:
      --rpc <RPC>            Node RPC base URL [default: http://127.0.0.1:5000]
      --chain-id <CHAIN_ID>  [default: 1]
  -h, --help                 Print help
```

### `keel send stake claim`

Claim the staking rewards you have accrued

```
keel send stake claim
```

```
Usage: keel send stake claim [OPTIONS]

Options:
      --rpc <RPC>            Node RPC base URL [default: http://127.0.0.1:5000]
      --chain-id <CHAIN_ID>  [default: 1]
  -h, --help                 Print help
```

### `keel send stake unjail`

Return a jailed validator to the candidate set once its jail term is over

```
keel send stake unjail
```

```
Usage: keel send stake unjail [OPTIONS]

Options:
      --rpc <RPC>            Node RPC base URL [default: http://127.0.0.1:5000]
      --chain-id <CHAIN_ID>  [default: 1]
  -h, --help                 Print help
```

### `keel send gov propose`

Propose: kind is a ProposalKind JSON (file or inline)

```
keel send gov propose "Pay the audit" '{"TreasurySpend":{"to":"<address>","asset":"USDT","amount":1000000}}' --description "Invoice 14, paid on delivery."
```

```
Usage: keel send gov propose [OPTIONS] <TITLE> <KIND>

Arguments:
  <TITLE>  
  <KIND>   

Options:
      --description <DESCRIPTION>  [default: ""]
      --rpc <RPC>                  Node RPC base URL [default: http://127.0.0.1:5000]
      --chain-id <CHAIN_ID>        [default: 1]
  -h, --help                       Print help
```

### `keel send gov vote`

Vote on an open proposal with your bonded KEEL: Yes, No, Abstain or Veto. A later vote replaces an earlier one

```
keel send gov vote 7 Yes
```

```
Usage: keel send gov vote [OPTIONS] <PROPOSAL_ID> <CHOICE>

Arguments:
  <PROPOSAL_ID>  
  <CHOICE>       

Options:
      --rpc <RPC>            Node RPC base URL [default: http://127.0.0.1:5000]
      --chain-id <CHAIN_ID>  [default: 1]
  -h, --help                 Print help
```

### `keel send gov execute`

Execute a proposal that passed, once its timelock is over. Anyone may

```
keel send gov execute 7
```

```
Usage: keel send gov execute [OPTIONS] <PROPOSAL_ID>

Arguments:
  <PROPOSAL_ID>  

Options:
      --rpc <RPC>            Node RPC base URL [default: http://127.0.0.1:5000]
      --chain-id <CHAIN_ID>  [default: 1]
  -h, --help                 Print help
```

### `keel send custody register`

Register (or rotate, with a higher epoch) this client's vault on a chain: the vault's compressed public key, its chain code and the URL of the client's signer

```
keel send custody register TRON --public-key <33-byte key hex> --chain-code <64 hex> --signer-url https://signer.example.com
```

```
Usage: keel send custody register [OPTIONS] --public-key <PUBLIC_KEY> --chain-code <CHAIN_CODE> --signer-url <SIGNER_URL> <CHAIN>

Arguments:
  <CHAIN>  

Options:
      --epoch <EPOCH>            [default: 1]
      --rpc <RPC>                Node RPC base URL [default: http://127.0.0.1:5000]
      --chain-id <CHAIN_ID>      [default: 1]
      --public-key <PUBLIC_KEY>  
      --chain-code <CHAIN_CODE>  
      --signer-url <SIGNER_URL>  
  -h, --help                     Print help
```

### `keel send custody address`

Ask for a deposit address inside a client's vault: the signer's own, or with `--owner` (signed by the custodian) one of the accounts it attested

```
keel send custody address TRON <client address> --owner <user address>
```

```
Usage: keel send custody address [OPTIONS] <CHAIN> <CUSTODIAN>

Arguments:
  <CHAIN>      
  <CUSTODIAN>  

Options:
      --owner <OWNER>        
      --rpc <RPC>            Node RPC base URL [default: http://127.0.0.1:5000]
      --chain-id <CHAIN_ID>  [default: 1]
  -h, --help                 Print help
```

### `keel send custody withdraw`

Withdraw a custody balance through the custodian's vault

```
keel send custody withdraw TRON.TRX <tron address> 1000000
```

```
Usage: keel send custody withdraw [OPTIONS] <ASSET> <TO> <AMOUNT>

Arguments:
  <ASSET>   
  <TO>      
  <AMOUNT>  

Options:
      --rpc <RPC>            Node RPC base URL [default: http://127.0.0.1:5000]
      --chain-id <CHAIN_ID>  [default: 1]
  -h, --help                 Print help
```

### `keel send custody swap`

Swap a balance between this custody and the network vault against the custodian's floats: `--to deposit` enters the chain's market, `--to custody` leaves it. No coins move on any external chain

```
keel send custody swap USDT 1000000 --to deposit --on-behalf-of <user address>
```

```
Usage: keel send custody swap [OPTIONS] --to <TO> <ASSET> <AMOUNT>

Arguments:
  <ASSET>   
  <AMOUNT>  

Options:
      --rpc <RPC>                    Node RPC base URL [default: http://127.0.0.1:5000]
      --to <TO>                      
      --chain-id <CHAIN_ID>          [default: 1]
      --on-behalf-of <ON_BEHALF_OF>  The custodian signs for one of the accounts in its custody
  -h, --help                         Print help
```

### `keel send custody withdraw-usdt`

Withdraw unified USDT from this custody on one network: `via` is that network's USDT (TRON.USDT, BSC.USDT, ETH.USDT), paid out of the custodian's own vault there. `amount` is in USDT units

```
keel send custody withdraw-usdt TRON.USDT <tron address> 1000000
```

```
Usage: keel send custody withdraw-usdt [OPTIONS] <VIA> <TO> <AMOUNT>

Arguments:
  <VIA>     
  <TO>      
  <AMOUNT>  

Options:
      --rpc <RPC>            Node RPC base URL [default: http://127.0.0.1:5000]
      --chain-id <CHAIN_ID>  [default: 1]
  -h, --help                 Print help
```

### `keel send custody pay-out`

Pay out of an account in your custody, signed by you as its custodian (or by a key with the `client-payouts` scope). For USDT, `--via` names the network's USDT to pay on

```
keel send custody pay-out <user address> USDT <tron address> 1000000 --via TRON.USDT --fee <fee account address>=50000
```

```
Usage: keel send custody pay-out [OPTIONS] <OWNER> <ASSET> <TO> <AMOUNT>

Arguments:
  <OWNER>   
  <ASSET>   
  <TO>      
  <AMOUNT>  

Options:
      --rpc <RPC>            Node RPC base URL [default: http://127.0.0.1:5000]
      --via <VIA>            
      --chain-id <CHAIN_ID>  [default: 1]
      --fee <FEE>            Your own fee on top, as `<address>=<amount>`, paid to an account in your custody in the same posting
  -h, --help                 Print help
```

### `keel send custody hold-deposits`

Credit deposits to your users on hold (`on`) until you release them, or straight to their balance (`off`)

```
keel send custody hold-deposits on
```

```
Usage: keel send custody hold-deposits [OPTIONS] <MODE>

Arguments:
  <MODE>  

Options:
      --rpc <RPC>            Node RPC base URL [default: http://127.0.0.1:5000]
      --chain-id <CHAIN_ID>  [default: 1]
  -h, --help                 Print help
```

### `keel send custody release`

Release a held deposit of `owner`: to the owner, or with `--to` to another account in your custody

```
keel send custody release <user address> USDT 1000000
```

```
Usage: keel send custody release [OPTIONS] <OWNER> <ASSET> <AMOUNT>

Arguments:
  <OWNER>   
  <ASSET>   
  <AMOUNT>  

Options:
      --rpc <RPC>            Node RPC base URL [default: http://127.0.0.1:5000]
      --to <TO>              
      --chain-id <CHAIN_ID>  [default: 1]
  -h, --help                 Print help
```

### `keel send custody transfer`

Move a custody balance to other accounts of the same client (its escrow account, the buyer, a fee account). No coins move. Several `--to` are one posting: all of them happen or none

```
keel send custody transfer USDT --to <buyer address>=1000000 --on-behalf-of <seller address> --memo trade-34
```

```
Usage: keel send custody transfer [OPTIONS] --to <TO> <ASSET>

Arguments:
  <ASSET>  

Options:
      --rpc <RPC>                    Node RPC base URL [default: http://127.0.0.1:5000]
      --to <TO>                      A payment as `<address>=<amount>`; repeat for more legs. As `<from>:<address>=<amount>` the leg is paid from another account of the same custodian, which only the custodian signs
      --chain-id <CHAIN_ID>          [default: 1]
      --on-behalf-of <ON_BEHALF_OF>  The custodian signs for one of the accounts in its custody
      --memo <MEMO>                  Your own reference, echoed in the event
  -h, --help                         Print help
```

### `keel send custody rotate`

Rotate this client's vault on a chain to a fresh key of its own: the new key, its chain code and the URL of the signer serving it (the old signer keeps serving the draining generation)

```
keel send custody rotate TRON --public-key <33-byte key hex> --chain-code <64 hex> --signer-url https://signer-2.example.com
```

```
Usage: keel send custody rotate [OPTIONS] --public-key <PUBLIC_KEY> --chain-code <CHAIN_CODE> --signer-url <SIGNER_URL> <CHAIN>

Arguments:
  <CHAIN>  

Options:
      --public-key <PUBLIC_KEY>    
      --rpc <RPC>                  Node RPC base URL [default: http://127.0.0.1:5000]
      --chain-code <CHAIN_CODE>    
      --chain-id <CHAIN_ID>        [default: 1]
      --signer-url <SIGNER_URL>    
      --activate-at <ACTIVATE_AT>  Activate at this height instead of at once
  -h, --help                       Print help
```

### `keel send custody cancel-rotation`

Drop a scheduled rotation before it activates

```
keel send custody cancel-rotation TRON
```

```
Usage: keel send custody cancel-rotation [OPTIONS] <CHAIN>

Arguments:
  <CHAIN>  

Options:
      --rpc <RPC>            Node RPC base URL [default: http://127.0.0.1:5000]
      --chain-id <CHAIN_ID>  [default: 1]
  -h, --help                 Print help
```

### `keel send custody retire`

Retire a draining generation once its grace is over (the custodian itself, or an observer reporting it empty)

```
keel send custody retire TRON <client address> 1
```

```
Usage: keel send custody retire [OPTIONS] <CHAIN> <CUSTODIAN> <GEN>

Arguments:
  <CHAIN>      
  <CUSTODIAN>  
  <GEN>        

Options:
      --rpc <RPC>            Node RPC base URL [default: http://127.0.0.1:5000]
      --chain-id <CHAIN_ID>  [default: 1]
  -h, --help                 Print help
```

### `keel send session authorize`

Let `key` sign for this account within `--scope`: `markets`, `p2p`, `client-ops` (a client's service: attestations, custody addresses, transfers and swaps), `client-payouts` (payouts from the accounts in its custody), or a sum of their bits

```
keel send session authorize <session key address> --scope client-ops --expires-in-secs 2505600
```

```
Usage: keel send session authorize [OPTIONS] --scope <SCOPE> <KEY>

Arguments:
  <KEY>  

Options:
      --rpc <RPC>
          Node RPC base URL [default: http://127.0.0.1:5000]
      --scope <SCOPE>
          
      --chain-id <CHAIN_ID>
          [default: 1]
      --expires-in-secs <EXPIRES_IN_SECS>
          Seconds from now until the key stops working (the chain caps it at `sessions.max_secs`, 30 days by default) [default: 2505600]
  -h, --help
          Print help
```

### `keel send session revoke`

Stop `key` from signing for this account

```
keel send session revoke <session key address>
```

```
Usage: keel send session revoke [OPTIONS] <KEY>

Arguments:
  <KEY>  

Options:
      --rpc <RPC>            Node RPC base URL [default: http://127.0.0.1:5000]
      --chain-id <CHAIN_ID>  [default: 1]
  -h, --help                 Print help
```

### `keel send house-quote`

Quote both sides of a pair for the house market maker (the account governance named as house operator)

```
keel send house-quote BTC-USDT --bid 100000@64900000000 --ask 100000@65100000000 --valid-until 120000
```

```
Usage: keel send house-quote [OPTIONS] --valid-until <VALID_UNTIL> <PAIR>

Arguments:
  <PAIR>  

Options:
      --bid <BID>                  
      --rpc <RPC>                  Node RPC base URL [default: http://127.0.0.1:5000]
      --ask <ASK>                  
      --chain-id <CHAIN_ID>        [default: 1]
      --valid-until <VALID_UNTIL>  
  -h, --help                       Print help
```

### `keel send buy-budget`

Buy extra action capacity for today with KEEL

```
keel send buy-budget 500
```

```
Usage: keel send buy-budget [OPTIONS] <ACTIONS>

Arguments:
  <ACTIONS>  

Options:
      --rpc <RPC>            Node RPC base URL [default: http://127.0.0.1:5000]
      --chain-id <CHAIN_ID>  [default: 1]
  -h, --help                 Print help
```

### `keel send lock-budget`

Lock KEEL (in orcas) for action capacity; the first lock of an address is free when it locks at least `budget.free_lock_min_keel`

```
keel send lock-budget 100000000
```

```
Usage: keel send lock-budget [OPTIONS] <AMOUNT>

Arguments:
  <AMOUNT>  

Options:
      --rpc <RPC>            Node RPC base URL [default: http://127.0.0.1:5000]
      --chain-id <CHAIN_ID>  [default: 1]
  -h, --help                 Print help
```

### `keel send unlock-budget`

Start returning locked KEEL (in orcas); it arrives after `budget.unlock_delay_secs`

```
keel send unlock-budget 100000000
```

```
Usage: keel send unlock-budget [OPTIONS] <AMOUNT>

Arguments:
  <AMOUNT>  

Options:
      --rpc <RPC>            Node RPC base URL [default: http://127.0.0.1:5000]
      --chain-id <CHAIN_ID>  [default: 1]
  -h, --help                 Print help
```

### `keel send buy-plan`

A client buys a plan period at this tier (1-based), starting now. Its account must have the tier's KEEL locked and hold the fee in the stable asset. A higher tier than the running one upgrades

```
keel send buy-plan 1
```

```
Usage: keel send buy-plan [OPTIONS] <TIER>

Arguments:
  <TIER>  

Options:
      --rpc <RPC>            Node RPC base URL [default: http://127.0.0.1:5000]
      --chain-id <CHAIN_ID>  [default: 1]
  -h, --help                 Print help
```

### `keel send set-plan-renewal`

The tier a client's plan renews at when its period ends; 0 stops renewal

```
keel send set-plan-renewal 1
```

```
Usage: keel send set-plan-renewal [OPTIONS] <TIER>

Arguments:
  <TIER>  

Options:
      --rpc <RPC>            Node RPC base URL [default: http://127.0.0.1:5000]
      --chain-id <CHAIN_ID>  [default: 1]
  -h, --help                 Print help
```

### `keel send client-profile`

A client's public profile: the name it is listed under, which no other client may hold, its website and a logo. The website shows as verified once `https://<website>/.well-known/keel.txt` contains the client's address

```
keel send client-profile --name "Acme Exchange" --website acme.example --logo https://acme.example/logo.png
```

```
Usage: keel send client-profile [OPTIONS] --name <NAME>

Options:
      --name <NAME>          
      --rpc <RPC>            Node RPC base URL [default: http://127.0.0.1:5000]
      --chain-id <CHAIN_ID>  [default: 1]
      --website <WEBSITE>    Host name only, such as exchange.example [default: ""]
      --logo <LOGO>          An https:// link to an image [default: ""]
  -h, --help                 Print help
```

### `keel send lightning register`

Register the observer's LND identity pubkey (33-byte hex)

```
keel send lightning register <lightning node id>
```

```
Usage: keel send lightning register [OPTIONS] <NODE_ID>

Arguments:
  <NODE_ID>  

Options:
      --rpc <RPC>            Node RPC base URL [default: http://127.0.0.1:5000]
      --chain-id <CHAIN_ID>  [default: 1]
  -h, --help                 Print help
```

### `keel send lightning fund`

Move vault BTC into this observer's pool: an outbound to `to` (sats)

```
keel send lightning fund 1000000 <observer address>
```

```
Usage: keel send lightning fund [OPTIONS] <AMOUNT> <TO>

Arguments:
  <AMOUNT>  
  <TO>      

Options:
      --rpc <RPC>            Node RPC base URL [default: http://127.0.0.1:5000]
      --chain-id <CHAIN_ID>  [default: 1]
  -h, --help                 Print help
```

### `keel send lightning sweep`

Announce the on-chain tx returning `amount` sats from the pool to the vault

```
keel send lightning sweep <bitcoin tx id> 1000000
```

```
Usage: keel send lightning sweep [OPTIONS] <TX_HASH> <AMOUNT>

Arguments:
  <TX_HASH>  
  <AMOUNT>   

Options:
      --rpc <RPC>            Node RPC base URL [default: http://127.0.0.1:5000]
      --chain-id <CHAIN_ID>  [default: 1]
  -h, --help                 Print help
```

### `keel send liquidity deposit`

Fund the pool with `amount` (smallest units) of `asset`; mints shares

```
keel send liquidity deposit USDT 1000000000
```

```
Usage: keel send liquidity deposit [OPTIONS] <ASSET> <AMOUNT>

Arguments:
  <ASSET>   
  <AMOUNT>  

Options:
      --rpc <RPC>            Node RPC base URL [default: http://127.0.0.1:5000]
      --chain-id <CHAIN_ID>  [default: 1]
  -h, --help                 Print help
```

### `keel send liquidity withdraw`

Burn `shares`; the pro-rata slice of every pool asset is released after the withdraw delay

```
keel send liquidity withdraw 1000000
```

```
Usage: keel send liquidity withdraw [OPTIONS] <SHARES>

Arguments:
  <SHARES>  

Options:
      --rpc <RPC>            Node RPC base URL [default: http://127.0.0.1:5000]
      --chain-id <CHAIN_ID>  [default: 1]
  -h, --help                 Print help
```

### `keel send raw`

Raw action JSON (keel_actions::Action serde form)

```
keel send raw '{"Transfer":{"to":"<address>","asset":"USDT","amount":1000000}}'
```

```
Usage: keel send raw [OPTIONS] <JSON>

Arguments:
  <JSON>  

Options:
      --rpc <RPC>            Node RPC base URL [default: http://127.0.0.1:5000]
      --chain-id <CHAIN_ID>  [default: 1]
  -h, --help                 Print help
```

### `keel ensure-capacity`

Make sure an account has at least `keel` whole KEEL locked for action capacity: locks the difference, or does nothing. For service accounts (a faucet, a validator's operator key) on a network, where there is no free budget

```
keel ensure-capacity --keel 100
```

```
Usage: keel ensure-capacity [OPTIONS] --keel <KEEL>

Options:
      --rpc <RPC>                  Node RPC base URL [default: http://127.0.0.1:5000]
      --secret <SECRET>            The signer's secret, 64 hex. On the command line it is visible to every user of the machine in the process list while the command runs: prefer `--secret-file` or the `KEEL_SECRET` variable. `-` reads it from standard input
      --chain-id <CHAIN_ID>        [default: 1]
      --secret-file <SECRET_FILE>  A file holding the secret (64 hex), readable by its owner only, as `keel keygen --out` writes it
      --keel <KEEL>                Whole KEEL that must be locked
      --wait <WAIT>                Poll until the receipt is available (seconds) [default: 30]
  -h, --help                       Print help
```

## `keel-node`

A validator or follower node.

- [`keel-node`](#keel-node)

### `keel-node`

Keelchain validator

```
keel-node --key-file /etc/keelchain/consensus.key --port 3000 --advertise <public ip>:3000 --genesis genesis.json --storage-dir /var/lib/keel
```

```
Usage: keel-node [OPTIONS] --storage-dir <STORAGE_DIR>

Options:
      --me <ME>
          `<seed>@<port>`: a key derived from a small number, and the listen port. For a devnet or a test network only: such a key can be guessed, and the node refuses it on mainnet. A real node takes `--key-file` and `--port`
      --key-file <KEY_FILE>
          File holding this node's consensus key: a 32-byte ed25519 secret as 64 hex characters, readable by its owner only (`keel keygen --out` writes one). With `--port`
      --port <PORT>
          The p2p listen port, with `--key-file`
      --participants <PARTICIPANTS>
          Every validator's consensus key, including this one: a key seed (devnet) or a 64-hex ed25519 public key. Omit with `--genesis` to take the set from the genesis file's validators
      --bootstrappers <BOOTSTRAPPERS>
          `<seed|pubkey>@<ip:port>` of peers to dial first
      --role <ROLE>
          `validator` (this key must be in the validator set) or `follower` (verify and serve only, never vote). Default: validator when the key is in the set, follower otherwise
      --sync-from <SYNC_FROM>
          RPC base URL of a running node to fetch the newest snapshot from when this node's storage is empty (state sync), e.g. https://testnet.keelchain.com/rpc
      --sync-verify <SYNC_VERIFY>
          A second node's RPC whose block record must confirm the snapshot's tip hash before it is installed
      --extra-peers <EXTRA_PEERS>
          Keys (seed or 64-hex) of follower nodes to keep connected in every epoch, on top of what the chain state knows (bonded validators and observers). Validators list their RPC followers here
      --advertise <ADVERTISE>
          Public `<ip:port>` other validators reach this node at. When set the p2p socket listens on 0.0.0.0:<port> with the production peer config; unset = loopback-only devnet behaviour
      --max-peers <MAX_PEERS>
          Upper bound of the peer set (validators plus followers). Defaults to today's peers plus eight; each slot costs memory up front
      --rpc-listen <RPC_LISTEN>
          Address the HTTP/WS API binds to [default: 127.0.0.1]
      --chain-id <CHAIN_ID>
          Chain id for a `--devnet` genesis (default: the devnet id)
      --print-genesis
          Print the genesis (JSON) that this node would start from and exit
      --print-identity
          Print this node's public identity for `keel genesis-build` and exit: the consensus key and the account address derived from `--me`
      --storage-dir <STORAGE_DIR>
          
      --log-level <LOG_LEVEL>
          [default: info]
      --genesis <GENESIS>
          Genesis file (serde JSON of keel_vm::Genesis)
      --devnet
          Build a devnet genesis: participants are validators, observers, arbitrators and attesters, and their account keys are funded
      --devnet-idle-ms <DEVNET_IDLE_MS>
          Devnet only: idle block interval in milliseconds (the chain default is 5000). Every node of the devnet must pass the same value
      --rpc-port <RPC_PORT>
          HTTP/WS API port (default: p2p port + 2000)
      --external-network <EXTERNAL_NETWORK>
          External network the vault deposit addresses are encoded for: mainnet | testnet | signet | regtest (devnet default: regtest)
      --snapshot-interval <SNAPSHOT_INTERVAL>
          Write a state snapshot every N blocks [default: 200]
      --retain-blocks <RETAIN_BLOCKS>
          Keep this many blocks of history below the newest snapshot and delete older segments (0 = keep the full history). A node needs no history to follow or to validate: it runs on the current state. Set it on validators; leave it at 0 on the archive nodes, which are what the indexer and anyone re-verifying the chain read from [default: 0]
      --compress-after-blocks <COMPRESS_AFTER_BLOCKS>
          Compress history segments older than this many blocks, in place (0 = never). Old blocks and receipts still read the same, a little slower, and take a fraction of the room. For archive nodes [default: 0]
      --blocks-per-epoch <BLOCKS_PER_EPOCH>
          Consensus epoch length in blocks (default: the staking module's `epoch_length_blocks`, so validator-set changes line up)
  -h, --help
          Print help
  -V, --version
          Print version
```

## `keel-observer`

An observer: watches the external networks, attests deposits, builds payouts.

- [`keel-observer run`](#keel-observer-run)
- [`keel-observer example-config`](#keel-observer-example-config)
- [`keel-observer dev-signer`](#keel-observer-dev-signer)
- [`keel-observer addresses`](#keel-observer-addresses)
- [`keel-observer register-vault`](#keel-observer-register-vault)

### `keel-observer run`

Run the daemon

```
keel-observer run --config observer.toml
```

```
Usage: keel-observer run --config <CONFIG>

Options:
      --config <CONFIG>  
  -h, --help             Print help
```

### `keel-observer example-config`

Print an example configuration

```
keel-observer example-config
```

```
Usage: keel-observer example-config

Options:
  -h, --help  Print help
```

### `keel-observer dev-signer`

Development signer over HTTP (`POST /sign`), standing in for a client's `keel-tss serve` in local end-to-end runs. Prints the key to register as the client's custody vault

```
keel-observer dev-signer --seed 1 --listen 127.0.0.1:7300
```

```
Usage: keel-observer dev-signer [OPTIONS] --seed <SEED>

Options:
      --seed <SEED>      
      --listen <LISTEN>  [default: 127.0.0.1:7300]
  -h, --help             Print help
```

### `keel-observer addresses`

Print the deposit addresses of a chain's active vault

```
keel-observer addresses --config observer.toml --chain TRON
```

```
Usage: keel-observer addresses --config <CONFIG> --chain <CHAIN>

Options:
      --config <CONFIG>  
      --chain <CHAIN>    
  -h, --help             Print help
```

### `keel-observer register-vault`

Submit a `RegisterVault` (devnet helper). With `--local-seed` the key of the development signer is registered

```
keel-observer register-vault --config observer.toml --chain TRON --public-key <33-byte key hex> --chain-code <64 hex> --signers <address>,<address>,<address> --threshold 2
```

```
Usage: keel-observer register-vault [OPTIONS] --config <CONFIG> --chain <CHAIN>

Options:
      --config <CONFIG>          
      --chain <CHAIN>            
      --epoch <EPOCH>            [default: 1]
      --public-key <PUBLIC_KEY>  
      --chain-code <CHAIN_CODE>  
      --local-seed <LOCAL_SEED>  
      --signers <SIGNERS>        Observer addresses (hex), comma separated; defaults to this observer
      --threshold <THRESHOLD>    [default: 1]
  -h, --help                     Print help
```

## `keel-indexer`

The indexer and read API behind the explorer.

- [`keel-indexer`](#keel-indexer)

### `keel-indexer`

Keelchain indexer + explorer API

```
keel-indexer --network testnet --node-rpc http://127.0.0.1:5000 --database-url postgres://keel:<password>@localhost/keel_indexer --listen 127.0.0.1:6100
```

```
Usage: keel-indexer [OPTIONS] --database-url <DATABASE_URL>

Options:
      --network <NETWORK>
          Network label reported on /v1/health (`testnet`, `mainnet`, `devnet`) [env: KEEL_NETWORK=] [default: testnet]
      --node-rpc <NODE_RPC>
          Node RPC base URL [env: KEEL_NODE_RPC=] [default: http://127.0.0.1:5000]
      --node-ws <NODE_WS>
          Node WebSocket URL (defaults to `<node-rpc>/v1/ws` with the ws scheme) [env: KEEL_NODE_WS=]
      --database-url <DATABASE_URL>
          Postgres URL [env: DATABASE_URL=]
      --listen <LISTEN>
          API listen address [env: KEEL_INDEXER_LISTEN=] [default: 127.0.0.1:6100]
      --external-network <EXTERNAL_NETWORK>
          External network label for links (`regtest`, `testnet`, `mainnet`) [env: KEEL_EXTERNAL_NETWORK=] [default: testnet]
      --concurrency <CONCURRENCY>
          Backfill fetch concurrency [default: 16]
      --batch <BATCH>
          Blocks per write transaction during backfill [default: 256]
      --backfill-from <BACKFILL_FROM>
          Re-scan for missing blocks from this height before following
      --retain-days <RETAIN_DAYS>
          Keep this many days of history (blocks, transactions, events, transfers, fills) in the database; older ranges are written to compressed files under `--archive-dir` and deleted. 0 keeps everything. Balances, orders, offers, trades and markets are not history and are never removed [env: KEEL_INDEXER_RETAIN_DAYS=] [default: 0]
      --archive-dir <ARCHIVE_DIR>
          Where archived history goes. Needed with a retention window [env: KEEL_INDEXER_ARCHIVE_DIR=]
      --archive-chunk <ARCHIVE_CHUNK>
          Blocks per archive file [env: KEEL_INDEXER_ARCHIVE_CHUNK=] [default: 100000]
  -h, --help
          Print help
  -V, --version
          Print version
```

## `keel-tss`

The vault signer: key ceremony and the signing service.

- [`keel-tss gen-primes`](#keel-tss-gen-primes)
- [`keel-tss keygen`](#keel-tss-keygen)
- [`keel-tss pubkey`](#keel-tss-pubkey)
- [`keel-tss serve`](#keel-tss-serve)

### `keel-tss gen-primes`

Generate the Paillier safe primes once (slow) and cache them

```
keel-tss gen-primes --out primes.json
```

```
Usage: keel-tss gen-primes --out <OUT>

Options:
      --out <OUT>  
  -h, --help       Print help
```

### `keel-tss keygen`

Run the distributed key generation ceremony

```
keel-tss keygen --index 0 --n 3 --t 2 --peers 10.0.0.1:7200,10.0.0.2:7200,10.0.0.3:7200 --eid vault-2026-11 --out share-0.json --primes primes.json
```

```
Usage: keel-tss keygen [OPTIONS] --index <INDEX> --n <N> --t <T> --eid <EID> --out <OUT>

Options:
      --scheme <SCHEME>              `ecdsa` (CGGMP21 on secp256k1: Bitcoin, Ethereum, BSC, Tron) or `eddsa` (FROST on Ed25519: Solana) [default: ecdsa]
      --index <INDEX>                
      --n <N>                        
      --t <T>                        
      --peers <PEERS>                Comma-separated host:port of every party, in index order
      --listen <LISTEN>              Listen address when it differs from `peers[index]`
      --eid <EID>                    Ceremony id every party agrees on
      --out <OUT>                    
      --primes <PRIMES>              Paillier primes (ecdsa only)
      --timeout-secs <TIMEOUT_SECS>  [default: 1800]
  -h, --help                         Print help
```

### `keel-tss pubkey`

Print the vault public key and chain code of a share

```
keel-tss pubkey --share share-0.json
```

```
Usage: keel-tss pubkey --share <SHARE>

Options:
      --share <SHARE>  
  -h, --help           Print help
```

### `keel-tss serve`

Serve signing requests for the local observer daemon

```
keel-tss serve --share share-0.json --peers 10.0.0.1:7200,10.0.0.2:7200,10.0.0.3:7200 --http 127.0.0.1:7100 --policy-rpc http://127.0.0.1:5000
```

```
Usage: keel-tss serve [OPTIONS]

Options:
      --share <SHARE>                The CGGMP21 share (secp256k1 chains)
      --eddsa-share <EDDSA_SHARE>    The FROST share (Solana). At least one share is needed; both must come from the same party set (index and n)
      --peers <PEERS>                
      --listen <LISTEN>              
      --http <HTTP>                  [default: 127.0.0.1:7100]
      --signers <SIGNERS>            Signer subset this party proposes when it coordinates (defaults to itself plus the lowest other indexes)
      --timeout-secs <TIMEOUT_SECS>  [default: 120]
      --policy-rpc <POLICY_RPC>      Node RPC whose outbound rows every signing request must match (the signing policy). Unset = sign any digest (devnet only)
  -h, --help                         Print help
```
