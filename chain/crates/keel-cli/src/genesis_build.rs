//! `keel genesis-build`: a real-network genesis from public keys only.
//!
//! The devnet genesis hands every role to the same seeds; a network with
//! several hosts and several parties needs the roles split: validators
//! (consensus key + account + bond), observers (the vault signers, with a
//! threshold), arbitrators, attesters, the parameter admin, and the
//! accounts funded at genesis. Nothing here needs a secret: each host
//! prints its keys with `keel-node --print-identity` and `keel keygen`,
//! and the workflow assembles them.
//!
//! ```text
//! keel genesis-build --chain-id 3 \
//!   --validator <consensus hex>:<address hex>:<bond> [--validator ...] \
//!   --observer <address> [--observer ...] --observer-threshold 2 \
//!   --arbitrator <address> --attester <address> --param-admin <address> \
//!   --fund <address>:KEEL:1000000000000 --fund <address>:USDT:1000000000000 \
//!   --params-json infra/testnet/genesis-params.json --out genesis.json
//! ```

use anyhow::{anyhow, bail, Context as _};
use keel_types::{Address, Amount, Asset};
use keel_vm::{
    genesis::{Genesis, GenesisAccount, GenesisValidator},
    Params,
};
use std::path::PathBuf;

#[derive(clap::Args, Debug, Clone)]
pub struct Args {
    /// `<consensus key hex>:<account address hex>:<bond>`; repeat per validator.
    #[arg(long = "validator", required = true)]
    pub validators: Vec<String>,
    /// Observer (vault signer) account address; repeat per observer.
    #[arg(long = "observer")]
    pub observers: Vec<String>,
    /// Signatures needed to move the vault (defaults to 2/3 of the observers).
    #[arg(long)]
    pub observer_threshold: Option<u32>,
    #[arg(long = "arbitrator")]
    pub arbitrators: Vec<String>,
    #[arg(long = "attester")]
    pub attesters: Vec<String>,
    /// House-quote operator for system-owned pairs.
    #[arg(long)]
    pub house_operator: Option<String>,
    /// `<address hex>:<ASSET>:<amount in smallest units>`; repeat per credit.
    #[arg(long = "fund")]
    pub funds: Vec<String>,
    /// JSON object of `Params` overrides; `budget` merges field by field.
    #[arg(long)]
    pub params_json: Option<PathBuf>,
    /// `<observer>:<account>`: the bonded account that answers for an
    /// observer. What the observer is slashed for, that account is
    /// slashed for. Repeatable.
    #[arg(long = "back")]
    pub backers: Vec<String>,
    /// A JSON file holding the Bitcoin header the light client starts
    /// from: `{"network","height","header","period_start_time"}`, as
    /// `infra/mainnet/btc-checkpoint.sh` writes it. With it deposits are
    /// credited from the first block and no checkpoint vote is needed.
    #[arg(long)]
    pub btc_checkpoint: Option<PathBuf>,
    /// The KEEL allocation issued at genesis: `default` for the tokenomics
    /// split (25% treasury, 15% team, 10% liquidity issued; community and
    /// validators minted over time), or a JSON file of
    /// `keel_vm::genesis::Allocation`. Omitted: no allocation, so the
    /// treasury starts empty (a test network that only needs funded keys).
    #[arg(long)]
    pub allocation: Option<String>,
    /// A team grant, `<address hex>:<share of the team bucket in basis
    /// points>`; repeat per grantee. With `--allocation`. The shares may
    /// not pass 10,000; what they leave ungranted stays in a reserve that
    /// no action can move, so a real network grants all of it.
    #[arg(long = "team", requires = "allocation")]
    pub team: Vec<String>,
    /// Write the genesis here (stdout when omitted).
    #[arg(long)]
    pub out: Option<PathBuf>,
    /// Write the supply statement of this genesis here: what is issued at
    /// the first block and to whom, every KEEL credit to an account, and
    /// what is left to be minted. It is what a network publishes beside
    /// its genesis so the launch supply is a number, not an estimate.
    #[arg(long)]
    pub supply_out: Option<PathBuf>,
}

fn address(s: &str, what: &str) -> anyhow::Result<Address> {
    Address::from_hex(s.trim()).ok_or_else(|| anyhow!("{what}: {s:?} is not a 64-hex address"))
}

fn addresses(list: &[String], what: &str) -> anyhow::Result<Vec<Address>> {
    list.iter().map(|s| address(s, what)).collect()
}

fn validator(s: &str) -> anyhow::Result<GenesisValidator> {
    let mut parts = s.split(':');
    let (Some(key), Some(addr), Some(bond), None) =
        (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        bail!("--validator must be <consensus key>:<address>:<bond>, got {s:?}");
    };
    let key = hex::decode(key.trim()).context("validator consensus key hex")?;
    let consensus_key: [u8; 32] = key
        .try_into()
        .map_err(|_| anyhow!("validator consensus key must be 32 bytes"))?;
    Ok(GenesisValidator {
        address: address(addr, "validator address")?,
        consensus_key,
        bond: bond.trim().parse().context("validator bond")?,
    })
}

fn fund(s: &str) -> anyhow::Result<GenesisAccount> {
    let mut parts = s.split(':');
    let (Some(addr), Some(asset), Some(amount), None) =
        (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        bail!("--fund must be <address>:<ASSET>:<amount>, got {s:?}");
    };
    Ok(GenesisAccount {
        address: address(addr, "fund address")?,
        asset: Asset::new(asset.trim()),
        amount: amount.trim().parse::<Amount>().context("fund amount")?,
    })
}

/// Apply a JSON object of overrides on top of `params`; `budget` merges.
pub fn merge_params(params: &Params, overrides: &serde_json::Value) -> anyhow::Result<Params> {
    let mut base = serde_json::to_value(params)?;
    let obj = overrides
        .as_object()
        .ok_or_else(|| anyhow!("params overrides must be a JSON object"))?;
    let target = base
        .as_object_mut()
        .ok_or_else(|| anyhow!("params did not serialize to an object"))?;
    for (k, v) in obj {
        if k.starts_with('_') {
            continue;
        }
        match (target.get_mut(k), v) {
            (Some(serde_json::Value::Object(cur)), serde_json::Value::Object(new)) => {
                for (kk, vv) in new {
                    cur.insert(kk.clone(), vv.clone());
                }
            }
            (Some(cur), _) => *cur = v.clone(),
            (None, _) => bail!("unknown parameter {k:?}"),
        }
    }
    let merged: Params = serde_json::from_value(base).context("merged params")?;
    anyhow::ensure!(
        merged.block_timing_ok() && merged.fee_split_ok(),
        "merged parameters fail validation"
    );
    Ok(merged)
}

pub fn build(args: &Args, chain_id: u32) -> anyhow::Result<Genesis> {
    let validators: Vec<GenesisValidator> = args
        .validators
        .iter()
        .map(|s| validator(s))
        .collect::<anyhow::Result<_>>()?;
    let mut g = Genesis::devnet(chain_id, &[], Vec::new());
    // A network, not a devnet: no free budget unless the overrides say so.
    g.params = Params::default();
    let observers = if args.observers.is_empty() {
        validators.iter().map(|v| v.address).collect()
    } else {
        addresses(&args.observers, "observer")?
    };
    let threshold = args
        .observer_threshold
        .unwrap_or((observers.len() as u32 * 2).div_ceil(3).max(1));
    anyhow::ensure!(
        threshold >= 1 && threshold as usize <= observers.len(),
        "observer threshold {threshold} must be between 1 and {}",
        observers.len()
    );
    g.validators = validators;
    g.observers = observers;
    g.observer_threshold = threshold;
    g.arbitrators = addresses(&args.arbitrators, "arbitrator")?;
    g.attesters = addresses(&args.attesters, "attester")?;
    g.accounts = args
        .funds
        .iter()
        .map(|s| fund(s))
        .collect::<anyhow::Result<_>>()?;
    for a in &g.accounts {
        anyhow::ensure!(
            g.assets.iter().any(|(asset, _, _)| *asset == a.asset),
            "--fund names unknown asset {}",
            a.asset.as_str()
        );
    }
    for s in &args.backers {
        let (observer, account) = s
            .split_once(':')
            .ok_or_else(|| anyhow!("--back must be <observer>:<account>, got {s:?}"))?;
        let observer = address(observer, "backed observer")?;
        anyhow::ensure!(
            g.observers.contains(&observer),
            "--back names {observer}, which is not an observer"
        );
        g.observer_backers
            .push((observer, address(account, "backing account")?));
    }
    if let Some(p) = &args.btc_checkpoint {
        let text = std::fs::read_to_string(p).with_context(|| format!("read {}", p.display()))?;
        let cp: keel_actions::BtcCheckpoint = serde_json::from_str(&text)
            .with_context(|| format!("{}: not a checkpoint", p.display()))?;
        // The same check the chain makes: a header that fails its own
        // proof of work would stop the genesis from building on every node.
        let mut probe = keel_vm::State::default();
        keel_vm::modules::vaults::apply_btc_checkpoint(&mut probe, &cp)
            .map_err(|e| anyhow!("{}: {e:?}", p.display()))?;
        g.btc_checkpoint = Some(cp);
    }
    if let Some(p) = &args.params_json {
        let text = std::fs::read_to_string(p).with_context(|| format!("read {}", p.display()))?;
        let overrides: serde_json::Value = serde_json::from_str(&text)?;
        g.params = merge_params(&g.params, &overrides)?;
    }
    g.allocation = match args.allocation.as_deref() {
        None => None,
        Some("default") => Some(keel_vm::genesis::Allocation::default()),
        Some(path) => Some(
            serde_json::from_str(
                &std::fs::read_to_string(path).with_context(|| format!("read {path}"))?,
            )
            .with_context(|| format!("{path}: not an Allocation"))?,
        ),
    };
    if let Some(alloc) = g.allocation.as_mut() {
        for grant in &args.team {
            let (address, share) = grant
                .split_once(':')
                .ok_or_else(|| anyhow!("--team {grant}: expected <address>:<basis points>"))?;
            let address = Address::from_hex(address)
                .ok_or_else(|| anyhow!("--team {grant}: not an address"))?;
            let share: u32 = share
                .parse()
                .map_err(|_| anyhow!("--team {grant}: the share is a number of basis points"))?;
            anyhow::ensure!(share > 0, "--team {grant}: the share must be above zero");
            anyhow::ensure!(
                !alloc.team.iter().any(|(a, _)| *a == address),
                "--team {grant}: this address is listed twice"
            );
            alloc.team.push((address, share));
        }
        let granted: u32 = alloc.team.iter().map(|(_, s)| *s).sum();
        anyhow::ensure!(
            granted <= 10_000,
            "team grants add up to {granted} basis points of the team bucket; at most 10000"
        );
        anyhow::ensure!(alloc.bps_ok(), "allocation shares must sum to 10000 bps");
    }
    if g.params.voting_period_blocks < Params::MIN_VOTING_PERIOD_BLOCKS
        || g.params.timelock_blocks < Params::MIN_TIMELOCK_BLOCKS
    {
        // Allowed, for a test network that votes in minutes; said out loud
        // so it is never how a real network starts by accident.
        eprintln!(
            "warning: voting_period_blocks {} / timelock_blocks {} are below the floors a vote may set ({} / {}); fine for a test network, not for mainnet",
            g.params.voting_period_blocks,
            g.params.timelock_blocks,
            Params::MIN_VOTING_PERIOD_BLOCKS,
            Params::MIN_TIMELOCK_BLOCKS
        );
    }
    if let Some(h) = args.house_operator.as_deref() {
        // The house operator is not part of `Genesis`; it is set by the
        // param admin after launch. Reject the flag until it is.
        bail!("--house-operator {h}: set the house operator through a ParamChange proposal after launch");
    }
    Ok(g)
}

/// The supply of a genesis, in orcas as strings: what exists at the first
/// block and where, every KEEL credit to an account, and the two amounts
/// left to be minted. The credits and the validators' bonds come out of the
/// community share, so they lower what the community reward can ever mint
/// by the same amount.
pub fn supply_statement(g: &Genesis, state: &keel_vm::State) -> serde_json::Value {
    let keel = Asset::new("KEEL");
    let system = |account: &str| {
        let key = keel_vm::modules::tokens::system_key(&keel, account);
        state.ledger.balance(&key).max(0) as u128
    };
    let credits: Vec<(Address, u128)> = g
        .accounts
        .iter()
        .filter(|a| a.asset == keel)
        .map(|a| (a.address, a.amount))
        .collect();
    let credited: u128 = credits.iter().map(|(_, amount)| *amount).sum();
    let bonded: u128 = g.validators.iter().map(|v| v.bond).sum();
    let (treasury, vesting, reserve, liquidity) = (
        system("treasury"),
        system("vesting"),
        system("team_reserve"),
        system("swap_pool"),
    );
    let issued = treasury + vesting + reserve + liquidity + credited + bonded;
    serde_json::json!({
        "chain_id": g.chain_id,
        "unit": "orcas (1 KEEL = 1,000,000 orcas)",
        "cap": keel_vm::modules::rewards::KEEL_CAP.to_string(),
        "allocation_issued": g.allocation.is_some(),
        "at_genesis": {
            "total": issued.to_string(),
            "treasury": treasury.to_string(),
            "team_vesting": vesting.to_string(),
            "team_reserve": reserve.to_string(),
            "liquidity": liquidity.to_string(),
            "validator_bonds": bonded.to_string(),
            "credited_to_accounts": credited.to_string(),
        },
        // Spendable from the first block by the accounts named. Charged to
        // the community share.
        "keel_credits": credits
            .iter()
            .map(|(address, amount)| serde_json::json!({ "address": address.to_hex(), "amount": amount.to_string() }))
            .collect::<Vec<_>>(),
        "minted_after_genesis": {
            "validators_cap": state.rewards.validator_cap.to_string(),
            "community_cap": state.rewards.community_cap.to_string(),
        },
    })
}

pub fn run(args: &Args, chain_id: u32) -> anyhow::Result<()> {
    let g = build(args, chain_id)?;
    // Building the state validates the ledger and the allocation.
    let state = g.build();
    let hash = hex::encode(state.compute_hash());
    let statement = supply_statement(&g, &state);
    if let Some(path) = &args.supply_out {
        std::fs::write(path, serde_json::to_string_pretty(&statement)?)?;
    }
    eprintln!(
        "supply at genesis: {} KEEL in total, of which {} KEEL credited to {} accounts and spendable from the first block",
        statement["at_genesis"]["total"].as_str().and_then(|v| v.parse::<u128>().ok()).unwrap_or(0) / 1_000_000,
        statement["at_genesis"]["credited_to_accounts"].as_str().and_then(|v| v.parse::<u128>().ok()).unwrap_or(0) / 1_000_000,
        statement["keel_credits"].as_array().map_or(0, Vec::len),
    );
    let json = serde_json::to_string_pretty(&g)?;
    match &args.out {
        Some(p) => {
            std::fs::write(p, json.as_bytes())?;
            eprintln!(
                "wrote {} (chain {}, {} validators, {} observers / threshold {}, state {hash})",
                p.display(),
                g.chain_id,
                g.validators.len(),
                g.observers.len(),
                g.observer_threshold
            );
        }
        None => println!("{json}"),
    }
    Ok(())
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use keel_crypto::Keypair;

    fn args() -> Args {
        let v: Vec<String> = (1..=3u64)
            .map(|i| {
                let a = Keypair::from_seed(i).address();
                format!("{}:{}:{}", hex::encode(a.0), a.to_hex(), 100_000_000_000u64)
            })
            .collect();
        let obs: Vec<String> = (1..=3u64)
            .map(|i| Keypair::from_seed(i).address().to_hex())
            .collect();
        Args {
            validators: v,
            observers: obs,
            observer_threshold: Some(2),
            arbitrators: vec![Keypair::from_seed(7).address().to_hex()],
            attesters: vec![Keypair::from_seed(8).address().to_hex()],
            house_operator: None,
            funds: vec![format!(
                "{}:KEEL:{}",
                Keypair::from_seed(9).address().to_hex(),
                5_000_000_000_000u64
            )],
            params_json: None,
            backers: Vec::new(),
            btc_checkpoint: None,
            allocation: None,
            team: Vec::new(),
            out: None,
            supply_out: None,
        }
    }

    /// The file mainnet starts from parses, names only real parameters and
    /// respects everything a vote would be held to.
    #[test]
    fn the_mainnet_parameter_file_is_valid_and_above_every_floor() {
        let text = include_str!("../../../../infra/mainnet/genesis-params.json");
        let overrides: serde_json::Value = serde_json::from_str(text).unwrap();
        let d = Params::default();
        let p = merge_params(&d, &overrides).unwrap();
        assert!(p.voting_period_blocks >= Params::MIN_VOTING_PERIOD_BLOCKS * 3);
        assert!(p.timelock_blocks >= Params::MIN_TIMELOCK_BLOCKS * 3);
        assert!(p.governance_timing_ok(&d));
        // A bond outlasts a slash vote, and the record of an epoch's
        // validators outlasts nothing a validator could wait out.
        assert!(p.unbonding_blocks > p.voting_period_blocks + p.timelock_blocks);
        assert!(p.unbonding_blocks > p.epoch_length_blocks * keel_vm::modules::faults::SETS_KEPT);
        assert!(p.confirmations_btc >= 3);
        assert!(p.deposit_daily_cap_usd_micro > 0);
        assert!(p.lightning_max_deposit_sats <= p.lightning_pool_cap_sats);
        assert_eq!(p.budget.base, 0, "no free actions on mainnet");
        // Every number the file sets is one a vote can change afterwards.
        let mut state = keel_vm::State {
            params: p.clone(),
            ..Default::default()
        };
        for (key, value) in overrides.as_object().unwrap() {
            if key.starts_with('_') {
                continue;
            }
            let now = value.as_u64().unwrap() as u128;
            keel_vm::modules::gov::change_param(&mut state, key, now + 1)
                .unwrap_or_else(|e| panic!("{key} cannot be changed by a vote: {e:?}"));
            assert_eq!(state.params.get(key), Some(now + 1), "{key}");
        }
    }

    #[test]
    fn backers_and_the_bitcoin_checkpoint_reach_the_genesis() {
        let mut a = args();
        let observer = Keypair::from_seed(2).address();
        let account = Keypair::from_seed(40).address();
        a.backers = vec![format!("{}:{}", observer.to_hex(), account.to_hex())];
        // The regtest genesis header: a real header that passes its own
        // proof of work.
        let header = "0100000000000000000000000000000000000000000000000000000000000000000000003ba3edfd7a7b12b27ac72c3e67768f617fc81bc3888a51323a9fb8aa4b1e5e4adae5494dffff7f2002000000";
        let dir = std::env::temp_dir().join(format!("keel-genesis-cp-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("checkpoint.json");
        std::fs::write(
            &file,
            format!(
                r#"{{"network":3,"height":0,"header":"{header}","period_start_time":1296688602}}"#
            ),
        )
        .unwrap();
        a.btc_checkpoint = Some(file.clone());
        let state = build(&a, 3).unwrap().build();
        assert_eq!(state.faults.backers.get(&observer), Some(&account));
        let chain = state.vaults.btc_chain.unwrap();
        assert_eq!((chain.checkpoint_height, chain.tip_height), (0, 0));
        // Backing an address that is not an observer, or a header that is
        // not a header, stops the build.
        let mut bad = args();
        bad.backers = vec![format!("{}:{}", account.to_hex(), account.to_hex())];
        assert!(build(&bad, 3).is_err());
        std::fs::write(
            &file,
            format!(
                r#"{{"network":3,"height":0,"header":"{}","period_start_time":1}}"#,
                &header[2..]
            ),
        )
        .unwrap();
        assert!(build(&a, 3).is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn roles_are_split_and_state_builds() {
        let g = build(&args(), 3).unwrap();
        assert_eq!(g.chain_id, 3);
        assert_eq!(g.validators.len(), 3);
        assert_eq!(g.observer_threshold, 2);
        assert_eq!(g.arbitrators, vec![Keypair::from_seed(7).address()]);
        assert_eq!(g.attesters, vec![Keypair::from_seed(8).address()]);
        let state = g.build();
        assert!(state.ledger.audit().mismatches.is_empty());
        assert_eq!(state.staking.validators.len(), 3);
    }

    #[test]
    fn the_allocation_is_issued_only_when_asked_for() {
        let keel = keel_types::Asset::new("KEEL");
        let treasury = |a: &Args| {
            let state = build(a, 3).unwrap().build();
            assert!(state.ledger.audit().mismatches.is_empty());
            let key = keel_vm::modules::tokens::system_key(&keel, "treasury");
            state.ledger.balance(&key).max(0) as u128
        };
        // Without the flag the treasury starts empty, as the testnet's does.
        assert_eq!(treasury(&args()), 0);
        // `default` issues 25% of the 21B cap to it.
        let mut with = args();
        with.allocation = Some("default".into());
        assert_eq!(treasury(&with), 5_250_000_000u128 * 1_000_000);
        let mut bad = args();
        bad.allocation = Some("/nonexistent/allocation.json".into());
        assert!(build(&bad, 3).is_err());
    }

    #[test]
    fn team_grants_are_issued_into_vesting_and_checked() {
        let keel = keel_types::Asset::new("KEEL");
        let a = Keypair::from_seed(40).address().to_hex();
        let b = Keypair::from_seed(41).address().to_hex();
        let system = |state: &keel_vm::State, account: &str| {
            let key = keel_vm::modules::tokens::system_key(&keel, account);
            state.ledger.balance(&key).max(0) as u128
        };
        let team_bucket = 3_150_000_000u128 * 1_000_000; // 15% of 21B
                                                         // Everything granted: nothing is left in the reserve.
        let mut all = args();
        all.allocation = Some("default".into());
        all.team = vec![format!("{a}:6000"), format!("{b}:4000")];
        let state = build(&all, 3).unwrap().build();
        assert_eq!(system(&state, "team_reserve"), 0);
        assert_eq!(system(&state, "vesting"), team_bucket);
        // Part granted: the rest waits in the reserve.
        let mut part = args();
        part.allocation = Some("default".into());
        part.team = vec![format!("{a}:2500")];
        let state = build(&part, 3).unwrap().build();
        assert_eq!(system(&state, "team_reserve"), team_bucket * 3 / 4);
        // Refused: more than the bucket, a repeated address, a bad entry.
        for team in [
            vec![format!("{a}:6000"), format!("{b}:4001")],
            vec![format!("{a}:10"), format!("{a}:10")],
            vec![format!("{a}:0")],
            vec!["nope:10".to_string()],
            vec![a.clone()],
        ] {
            let mut bad = args();
            bad.allocation = Some("default".into());
            bad.team = team.clone();
            assert!(build(&bad, 3).is_err(), "{team:?}");
        }
    }

    #[test]
    fn the_supply_statement_adds_up_to_the_cap() {
        let mut with = args();
        with.allocation = Some("default".into());
        let g = build(&with, 3).unwrap();
        let state = g.build();
        let s = supply_statement(&g, &state);
        let n = |v: &serde_json::Value| v.as_str().unwrap().parse::<u128>().unwrap();
        let cap = n(&s["cap"]);
        let at = &s["at_genesis"];
        // The one account funded in `args`: 5,000,000 KEEL, listed by address.
        let credited = n(&at["credited_to_accounts"]);
        assert_eq!(credited, 5_000_000_000_000);
        assert_eq!(s["keel_credits"].as_array().unwrap().len(), 1);
        assert_eq!(n(&s["keel_credits"][0]["amount"]), credited);
        // Three validators bonded 100,000 KEEL each.
        let bonds = n(&at["validator_bonds"]);
        assert_eq!(bonds, 300_000_000_000);
        // The credits and the bonds come out of the community share: its
        // cap is the 25% less both.
        assert_eq!(
            n(&s["minted_after_genesis"]["community_cap"]),
            cap / 4 - credited - bonds
        );
        // Everything at genesis plus everything left to mint is the cap,
        // to the orca.
        let buckets = n(&at["treasury"])
            + n(&at["team_vesting"])
            + n(&at["team_reserve"])
            + n(&at["liquidity"]);
        assert_eq!(n(&at["total"]), buckets + credited + bonds);
        assert_eq!(
            n(&at["total"])
                + n(&s["minted_after_genesis"]["community_cap"])
                + n(&s["minted_after_genesis"]["validators_cap"]),
            cap
        );
    }

    #[test]
    fn params_merge_and_reject_unknown_keys() {
        let p = Params::default();
        let merged = merge_params(
            &p,
            &serde_json::json!({ "voting_period_blocks": 60, "budget": { "base": 5 }, "_note": 1 }),
        )
        .unwrap();
        assert_eq!(merged.voting_period_blocks, 60);
        assert_eq!(merged.budget.base, 5);
        assert_eq!(merged.budget.max_per_block, p.budget.max_per_block);
        assert!(merge_params(&p, &serde_json::json!({ "nope": 1 })).is_err());
    }

    #[test]
    fn bad_inputs_are_refused() {
        let mut a = args();
        a.observer_threshold = Some(4);
        assert!(build(&a, 3).is_err());
        let mut a = args();
        a.funds = vec!["zz:KEEL:1".into()];
        assert!(build(&a, 3).is_err());
        let mut a = args();
        a.funds = vec![format!(
            "{}:DOGE:1",
            Keypair::from_seed(9).address().to_hex()
        )];
        assert!(build(&a, 3).is_err());
    }
}
