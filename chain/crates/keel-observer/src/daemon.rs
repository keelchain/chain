//! Wires the loops: sync (vault registrations → address books), deposits,
//! outbound, fees. Every loop tolerates node errors and retries on its
//! interval.

use crate::{
    chains::{
        btc::{self, BitcoinRpc, HttpBitcoin},
        eth::{BeaconApi, EthRpc, HttpBeacon, HttpEth},
        sol::{HttpSol, SolRpc},
        tron::{HttpTron, TronApi},
        AddressBook,
    },
    config::Config,
    deposits::{self, DepositContext, EthScanner},
    fees, outbound, rpc,
    rpc::{ChainParams, FallbackKeys, HttpSttRpc, SttRpc, Submitter},
    state::StateFile,
    tss::{self, LocalSigner, TssClient},
};
use keel_actions::Chain;
use keel_chains::Network;
use keel_crypto::Keypair;
use keel_types::Address;
use std::{sync::Arc, time::Duration};
use tokio::sync::RwLock;

/// Address books per chain, refreshed by the sync loop.
#[derive(Default)]
pub struct Books {
    pub bitcoin: Option<AddressBook>,
    pub ethereum: Option<AddressBook>,
    pub bsc: Option<AddressBook>,
    pub tron: Option<AddressBook>,
    pub solana: Option<AddressBook>,
    pub params: ChainParams,
    /// Client-owned custody vaults, watched like the network vault; their
    /// outbounds are signed by each vault's own signer.
    pub custody: Vec<AddressBook>,
}

pub struct Nodes {
    pub lnd: Option<Arc<dyn crate::lightning::LndApi>>,
    pub bitcoin: Option<Arc<dyn BitcoinRpc>>,
    pub ethereum: Option<Arc<dyn EthRpc>>,
    pub beacon: Option<Arc<dyn BeaconApi>>,
    pub bsc: Option<Arc<dyn EthRpc>>,
    pub tron: Option<Arc<dyn TronApi>>,
    pub solana: Option<Arc<dyn SolRpc>>,
    /// Extra EVM networks for recoveries, by chain id (`[recovery] evm`).
    pub recovery_evm: Vec<(u64, Arc<dyn EthRpc>)>,
}

/// The node client named by the config, with the receipts fallback wired
/// when `[vault_fallback]` is present (its vault key comes from the config
/// or, with `tss_url = "local:<seed>"`, from the development signer).
pub fn keel_rpc(cfg: &Config) -> anyhow::Result<HttpSttRpc> {
    let Some(fb) = &cfg.vault_fallback else {
        return Ok(HttpSttRpc::new(&cfg.keel_rpc_url));
    };
    let (public_key, chain_code) = match (
        &fb.public_key,
        &fb.chain_code,
        cfg.tss_url.strip_prefix("local:"),
    ) {
        (Some(pk), Some(cc), _) => {
            let pk: [u8; 33] = hex::decode(pk.trim())?
                .try_into()
                .map_err(|_| anyhow::anyhow!("vault_fallback.public_key must be 33 bytes"))?;
            let cc: [u8; 32] = hex::decode(cc.trim())?
                .try_into()
                .map_err(|_| anyhow::anyhow!("vault_fallback.chain_code must be 32 bytes"))?;
            (pk, cc)
        }
        (None, None, Some(seed)) => {
            let s = LocalSigner::from_seed(&hex::decode(seed.trim())?)?;
            (s.public_key(), s.chain_code())
        }
        _ => anyhow::bail!(
            "vault_fallback needs public_key and chain_code, or tss_url = \"local:<seed>\""
        ),
    };
    let signers = fb
        .signers
        .iter()
        .map(|s| {
            Address::from_hex(s.trim())
                .ok_or_else(|| anyhow::anyhow!("vault_fallback.signers: bad address {s}"))
        })
        .collect::<anyhow::Result<Vec<_>>>()?;
    if signers.is_empty() {
        anyhow::bail!("vault_fallback.signers must not be empty");
    }
    tracing::warn!("vault view rebuilt from block receipts (devnet fallback, see API.md)");
    Ok(HttpSttRpc::with_fallback(
        &cfg.keel_rpc_url,
        Some(FallbackKeys {
            public_key,
            chain_code,
            signers,
            threshold: fb.threshold,
        }),
    ))
}

pub struct Daemon {
    pub cfg: Config,
    pub rpc: Arc<dyn SttRpc>,
    pub submitter: Arc<Submitter>,
    pub state: Arc<StateFile>,
    pub tss: Arc<dyn TssClient>,
    pub nodes: Nodes,
    pub books: Arc<RwLock<Books>>,
}

impl Daemon {
    /// Build from the config with real HTTP clients.
    pub async fn connect(cfg: Config, key: Keypair) -> anyhow::Result<Self> {
        let rpc: Arc<dyn SttRpc> = Arc::new(keel_rpc(&cfg)?);
        let status = rpc.status().await?;
        let state = Arc::new(StateFile::load(&cfg.state_file)?);
        let submitter = Arc::new(Submitter::new(
            rpc.clone(),
            key,
            status.chain_id,
            state.clone(),
        ));
        let tss: Arc<dyn TssClient> = Arc::from(tss::client_from_url(&cfg.tss_url)?);
        let nodes = Nodes {
            lnd: match &cfg.lightning {
                Some(c) => Some(Arc::new(crate::lightning::HttpLnd::new(c)?)
                    as Arc<dyn crate::lightning::LndApi>),
                None => None,
            },
            bitcoin: cfg
                .bitcoin
                .as_ref()
                .map(|c| Arc::new(HttpBitcoin::new(c)) as Arc<dyn BitcoinRpc>),
            ethereum: cfg
                .ethereum
                .as_ref()
                .map(|c| Arc::new(HttpEth::new(c)) as Arc<dyn EthRpc>),
            beacon: cfg
                .ethereum
                .as_ref()
                .and_then(|c| c.beacon_url.as_deref())
                .map(|u| Arc::new(HttpBeacon::new(u)) as Arc<dyn BeaconApi>),
            bsc: cfg
                .bsc
                .as_ref()
                .map(|c| Arc::new(HttpEth::new(c)) as Arc<dyn EthRpc>),
            tron: cfg
                .tron
                .as_ref()
                .map(|c| Arc::new(HttpTron::new(c)) as Arc<dyn TronApi>),
            solana: cfg
                .solana
                .as_ref()
                .map(|c| Arc::new(HttpSol::new(c)) as Arc<dyn SolRpc>),
            recovery_evm: cfg
                .recovery
                .evm
                .iter()
                .map(|e| {
                    let c = crate::config::EthereumConfig {
                        rpc_url: e.rpc_url.clone(),
                        beacon_url: None,
                        network: Network::Mainnet,
                        tokens: Vec::new(),
                        log_window: 2000,
                        fallback_priority_wei: 1_000_000_000,
                        hot_index: 0,
                        native_scan_blocks: 64,
                    };
                    (e.chain_id, Arc::new(HttpEth::new(&c)) as Arc<dyn EthRpc>)
                })
                .collect(),
        };
        tracing::info!(chain_id = status.chain_id, height = status.height, observer = %submitter.address(), "connected to the Keel node");
        Ok(Self {
            cfg,
            rpc,
            submitter,
            state,
            tss,
            nodes,
            books: Arc::new(RwLock::new(Books::default())),
        })
    }

    /// Refresh vault registrations and derive address books.
    pub async fn sync_once(&self) -> anyhow::Result<()> {
        let params = self.rpc.params().await?;
        let mut books = self.books.write().await;
        books.params = params;
        if let Some(c) = &self.cfg.bitcoin {
            if let Some(v) = self.rpc.vault(Chain::Bitcoin).await? {
                let book = AddressBook::build(v, c.network)?;
                if let Some(rpc) = &self.nodes.bitcoin {
                    let upto = self.state.cursor("btc:imported_upto").unwrap_or(0);
                    match btc::ensure_wallet(
                        rpc.as_ref(),
                        &c.wallet,
                        &book,
                        upto,
                        c.network == Network::Regtest,
                    )
                    .await
                    {
                        Ok(new_upto) => self.state.set_cursor("btc:imported_upto", new_upto)?,
                        Err(e) => tracing::warn!(error = %e, "bitcoin wallet import failed"),
                    }
                }
                books.bitcoin = Some(book);
            }
        }
        if let Some(c) = &self.cfg.ethereum {
            if let Some(v) = self.rpc.vault(Chain::Ethereum).await? {
                books.ethereum = Some(AddressBook::build(v, c.network)?);
            }
        }
        if let Some(c) = &self.cfg.bsc {
            if let Some(v) = self.rpc.vault(Chain::Bsc).await? {
                books.bsc = Some(AddressBook::build(v, c.network)?);
            }
        }
        if self.cfg.tron.is_some() {
            if let Some(v) = self.rpc.vault(Chain::Tron).await? {
                books.tron = Some(AddressBook::build(v, Network::Mainnet)?);
            }
        }
        if let Some(c) = &self.cfg.solana {
            if let Some(v) = self.rpc.vault(Chain::Solana).await? {
                books.solana = Some(AddressBook::build(v, c.network)?);
            }
        }
        // Client vaults: same derivation, the network observer set as the
        // builders (every observer may build; takeover order as usual).
        let mut custody = Vec::new();
        for mut view in self.rpc.custody_vaults().await? {
            let (network, network_book) = match view.chain {
                Chain::Bitcoin => match &self.cfg.bitcoin {
                    Some(c) => (c.network, books.bitcoin.as_ref()),
                    None => continue,
                },
                Chain::Ethereum => match &self.cfg.ethereum {
                    Some(c) => (c.network, books.ethereum.as_ref()),
                    None => continue,
                },
                Chain::Bsc => match &self.cfg.bsc {
                    Some(c) => (c.network, books.bsc.as_ref()),
                    None => continue,
                },
                Chain::Tron => {
                    if self.cfg.tron.is_none() {
                        continue;
                    }
                    (Network::Mainnet, books.tron.as_ref())
                }
                Chain::Solana => match &self.cfg.solana {
                    Some(c) => (c.network, books.solana.as_ref()),
                    None => continue,
                },
            };
            view.signers = network_book
                .map(|b| b.vault.signers.clone())
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| vec![self.submitter.address()]);
            view.threshold = 1;
            let book = match AddressBook::build(view, network) {
                Ok(b) => b,
                Err(e) => {
                    tracing::warn!(error = %e, "custody vault skipped");
                    continue;
                }
            };
            if book.chain == Chain::Bitcoin {
                if let (Some(rpc), Some(c)) = (&self.nodes.bitcoin, &self.cfg.bitcoin) {
                    let cursor = format!("btc:imported_upto:{}", book.key_prefix());
                    let upto = self.state.cursor(&cursor).unwrap_or(0);
                    match btc::ensure_wallet(
                        rpc.as_ref(),
                        &c.wallet,
                        &book,
                        upto,
                        c.network == Network::Regtest,
                    )
                    .await
                    {
                        Ok(new_upto) => self.state.set_cursor(&cursor, new_upto)?,
                        Err(e) => {
                            tracing::warn!(error = %e, "custody wallet import failed")
                        }
                    }
                }
            }
            custody.push(book);
        }
        books.custody = custody;
        tracing::debug!(
            btc = books.bitcoin.as_ref().map(AddressBook::len),
            eth = books.ethereum.as_ref().map(AddressBook::len),
            bsc = books.bsc.as_ref().map(AddressBook::len),
            tron = books.tron.as_ref().map(AddressBook::len),
            solana = books.solana.as_ref().map(AddressBook::len),
            custody = books.custody.len(),
            "address books synced"
        );
        Ok(())
    }

    pub async fn deposits_once(
        &self,
        eth_scanner: &mut EthScanner,
        bsc_scanner: &mut EthScanner,
    ) -> anyhow::Result<()> {
        let books = self.books.read().await;
        let ctx = DepositContext {
            submitter: &self.submitter,
            state: &self.state,
            params: &books.params,
        };
        if let (Some(rpc), Some(book), Some(cfg)) =
            (&self.nodes.bitcoin, &books.bitcoin, &self.cfg.bitcoin)
        {
            if let Err(e) = deposits::scan_bitcoin(&ctx, rpc.as_ref(), book, cfg).await {
                tracing::warn!(error = %e, "bitcoin deposit scan failed");
            }
        }
        if let (Some(rpc), Some(book), Some(cfg)) =
            (&self.nodes.ethereum, &books.ethereum, &self.cfg.ethereum)
        {
            let beacon = self.nodes.beacon.as_deref();
            if let Err(e) =
                deposits::scan_evm(&ctx, rpc.as_ref(), beacon, eth_scanner, book, cfg).await
            {
                tracing::warn!(error = %e, "ethereum deposit scan failed");
            }
        }
        if let (Some(rpc), Some(book), Some(cfg)) = (&self.nodes.bsc, &books.bsc, &self.cfg.bsc) {
            if let Err(e) =
                deposits::scan_evm(&ctx, rpc.as_ref(), None, bsc_scanner, book, cfg).await
            {
                tracing::warn!(error = %e, "bsc deposit scan failed");
            }
        }
        for book in &books.custody {
            let r = match book.chain {
                Chain::Bitcoin => match (&self.nodes.bitcoin, &self.cfg.bitcoin) {
                    (Some(rpc), Some(cfg)) => {
                        deposits::scan_bitcoin(&ctx, rpc.as_ref(), book, cfg).await
                    }
                    _ => continue,
                },
                Chain::Ethereum => match (&self.nodes.ethereum, &self.cfg.ethereum) {
                    (Some(rpc), Some(cfg)) => {
                        let beacon = self.nodes.beacon.as_deref();
                        deposits::scan_evm(&ctx, rpc.as_ref(), beacon, eth_scanner, book, cfg).await
                    }
                    _ => continue,
                },
                Chain::Bsc => match (&self.nodes.bsc, &self.cfg.bsc) {
                    (Some(rpc), Some(cfg)) => {
                        deposits::scan_evm(&ctx, rpc.as_ref(), None, bsc_scanner, book, cfg).await
                    }
                    _ => continue,
                },
                Chain::Tron => match (&self.nodes.tron, &self.cfg.tron) {
                    (Some(api), Some(cfg)) => {
                        deposits::scan_tron(&ctx, api.as_ref(), book, cfg).await
                    }
                    _ => continue,
                },
                Chain::Solana => match (&self.nodes.solana, &self.cfg.solana) {
                    (Some(rpc), Some(cfg)) => {
                        deposits::scan_solana(&ctx, rpc.as_ref(), book, cfg).await
                    }
                    _ => continue,
                },
            };
            if let Err(e) = r {
                tracing::warn!(error = %e, chain = book.chain.as_str(), "custody deposit pass failed");
            }
        }
        if let (Some(rpc), Some(book), Some(cfg)) =
            (&self.nodes.solana, &books.solana, &self.cfg.solana)
        {
            if let Err(e) = deposits::scan_solana(&ctx, rpc.as_ref(), book, cfg).await {
                tracing::warn!(error = %e, "solana deposit scan failed");
            }
        }
        if let (Some(api), Some(book), Some(cfg)) = (&self.nodes.tron, &books.tron, &self.cfg.tron)
        {
            if let Err(e) = deposits::scan_tron(&ctx, api.as_ref(), book, cfg).await {
                tracing::warn!(error = %e, "tron deposit scan failed");
            }
        }
        Ok(())
    }

    pub async fn outbound_once(&self) -> anyhow::Result<()> {
        let rows = self.rpc.outbounds("Batched").await?;
        if rows.is_empty() {
            return Ok(());
        }
        let books = self.books.read().await;
        let ctx = outbound::OutboundContext {
            submitter: &self.submitter,
            state: &self.state,
            params: &books.params,
            tss: self.tss.as_ref(),
            cfg: &self.cfg.outbound,
        };
        if let (Some(rpc), Some(book), Some(cfg)) =
            (&self.nodes.bitcoin, &books.bitcoin, &self.cfg.bitcoin)
        {
            if let Err(e) = outbound::process_bitcoin(&ctx, rpc.as_ref(), book, cfg, &rows).await {
                tracing::warn!(error = %e, "bitcoin outbound pass failed");
            }
        }
        if let (Some(rpc), Some(book), Some(cfg)) =
            (&self.nodes.ethereum, &books.ethereum, &self.cfg.ethereum)
        {
            if let Err(e) = outbound::process_evm(&ctx, rpc.as_ref(), book, cfg, &rows).await {
                tracing::warn!(error = %e, "ethereum outbound pass failed");
            }
        }
        if let (Some(rpc), Some(book), Some(cfg)) = (&self.nodes.bsc, &books.bsc, &self.cfg.bsc) {
            if let Err(e) = outbound::process_evm(&ctx, rpc.as_ref(), book, cfg, &rows).await {
                tracing::warn!(error = %e, "bsc outbound pass failed");
            }
        }
        if let (Some(api), Some(book), Some(cfg)) = (&self.nodes.tron, &books.tron, &self.cfg.tron)
        {
            if let Err(e) = outbound::process_tron(&ctx, api.as_ref(), book, cfg, &rows).await {
                tracing::warn!(error = %e, "tron outbound pass failed");
            }
        }
        if let (Some(rpc), Some(book), Some(cfg)) =
            (&self.nodes.solana, &books.solana, &self.cfg.solana)
        {
            if let Err(e) = outbound::process_solana(&ctx, rpc.as_ref(), book, cfg, &rows).await {
                tracing::warn!(error = %e, "solana outbound pass failed");
            }
        }
        // Client vaults: built and broadcast here, signed by the client's
        // own signer (its `keel-tss serve` or a compatible `POST /sign`).
        // A vault may have several live generations (books); each batch is
        // paid from one of them: the generation the chain prefers when it
        // can fund the batch, else the active one. One key per transaction.
        let mut seen: std::collections::BTreeSet<u64> = std::collections::BTreeSet::new();
        for row in rows
            .iter()
            .filter(|r| r.custodian.is_some() && r.status == "Batched")
        {
            let (Some(custodian), Some(batch_id)) = (row.custodian, row.batch_id) else {
                continue;
            };
            if !seen.insert(batch_id) {
                continue;
            }
            let batch_rows: Vec<rpc::OutboundRow> = rows
                .iter()
                .filter(|r| r.batch_id == Some(batch_id))
                .cloned()
                .collect();
            let gens: Vec<&AddressBook> = books
                .custody
                .iter()
                .filter(|b| b.vault.custodian == Some(custodian) && b.chain == row.chain)
                .collect();
            let active = gens.iter().copied().find(|b| b.vault.is_active());
            let preferred = row
                .gen
                .and_then(|g| gens.iter().copied().find(|b| b.vault.gen == g));
            let mut candidates: Vec<&AddressBook> = Vec::new();
            for b in [preferred, active].into_iter().flatten() {
                if !candidates.iter().any(|c| c.vault.gen == b.vault.gen) {
                    candidates.push(b);
                }
            }
            let Some(book) = self.first_funded(&candidates, &batch_rows).await else {
                tracing::warn!(batch_id, "no custody generation can pay this batch yet");
                continue;
            };
            let Some(url) = book.vault.signer_url.as_deref() else {
                continue;
            };
            let signer = tss::HttpTss::new(url);
            let ctx = outbound::OutboundContext {
                submitter: &self.submitter,
                state: &self.state,
                params: &books.params,
                tss: &signer,
                cfg: &self.cfg.outbound,
            };
            let rows = &batch_rows[..];
            let r = match book.chain {
                Chain::Bitcoin => match (&self.nodes.bitcoin, &self.cfg.bitcoin) {
                    (Some(rpc), Some(cfg)) => {
                        outbound::process_bitcoin(&ctx, rpc.as_ref(), book, cfg, rows).await
                    }
                    _ => continue,
                },
                Chain::Ethereum | Chain::Bsc => {
                    match (self.evm_node(book.chain), self.evm_cfg(book.chain)) {
                        (Some(rpc), Some(cfg)) => {
                            outbound::process_evm(&ctx, rpc.as_ref(), book, cfg, rows).await
                        }
                        _ => continue,
                    }
                }
                Chain::Tron => match (&self.nodes.tron, &self.cfg.tron) {
                    (Some(api), Some(cfg)) => {
                        outbound::process_tron(&ctx, api.as_ref(), book, cfg, rows).await
                    }
                    _ => continue,
                },
                Chain::Solana => match (&self.nodes.solana, &self.cfg.solana) {
                    (Some(rpc), Some(cfg)) => {
                        outbound::process_solana(&ctx, rpc.as_ref(), book, cfg, rows).await
                    }
                    _ => continue,
                },
            };
            if let Err(e) = r {
                tracing::warn!(error = %e, chain = book.chain.as_str(), "custody outbound pass failed");
            }
        }
        Ok(())
    }

    /// The EVM node and config of `chain` (Ethereum or BSC).
    fn evm_node(&self, chain: Chain) -> Option<&Arc<dyn EthRpc>> {
        match chain {
            Chain::Ethereum => self.nodes.ethereum.as_ref(),
            Chain::Bsc => self.nodes.bsc.as_ref(),
            _ => None,
        }
    }

    fn evm_cfg(&self, chain: Chain) -> Option<&crate::config::EthereumConfig> {
        match chain {
            Chain::Ethereum => self.cfg.ethereum.as_ref(),
            Chain::Bsc => self.cfg.bsc.as_ref(),
            _ => None,
        }
    }

    /// The first candidate generation whose coins cover a batch (its
    /// preferred one, then the active one); the last candidate when none
    /// can be checked, so a batch is never silently dropped.
    async fn first_funded<'a>(
        &self,
        candidates: &[&'a AddressBook],
        rows: &[rpc::OutboundRow],
    ) -> Option<&'a AddressBook> {
        let needed: u128 = rows.iter().map(|r| r.amount).sum();
        for (i, book) in candidates.iter().enumerate() {
            let last = i + 1 == candidates.len();
            let have = match book.chain {
                Chain::Bitcoin => match &self.nodes.bitcoin {
                    Some(rpc) => btc::list_unspent(rpc.as_ref(), 1)
                        .await
                        .ok()
                        .and_then(|u| btc::vault_utxos(&u, book).ok())
                        .map(|u| u.iter().map(|x| x.value as u128).sum::<u128>()),
                    None => None,
                },
                Chain::Ethereum | Chain::Bsc => {
                    match (self.evm_node(book.chain), self.evm_cfg(book.chain)) {
                        (Some(rpc), Some(cfg)) => {
                            let hot = book.address(cfg.hot_index)?;
                            let native = crate::chains::native_asset(book.chain);
                            let asset = rows.first().map(|r| r.asset.as_str()).unwrap_or(native);
                            if asset == native {
                                crate::chains::eth::balance(rpc.as_ref(), hot).await.ok()
                            } else {
                                let symbol = asset.split_once('.').map(|(_, s)| s).unwrap_or(asset);
                                match cfg.tokens.iter().find(|t| t.symbol == symbol) {
                                    Some(t) => crate::chains::eth::token_balance(
                                        rpc.as_ref(),
                                        &t.contract,
                                        hot,
                                    )
                                    .await
                                    .ok(),
                                    None => None,
                                }
                            }
                        }
                        _ => None,
                    }
                }
                Chain::Tron => match (&self.nodes.tron, &self.cfg.tron) {
                    (Some(api), Some(cfg)) => {
                        let hot = book.address(cfg.hot_index)?;
                        let asset = rows.first().map(|r| r.asset.as_str()).unwrap_or("TRON.TRX");
                        match crate::chains::tron::account_balances(api.as_ref(), hot).await {
                            Ok((trx, trc20)) => {
                                if asset == "TRON.TRX" {
                                    Some(trx)
                                } else {
                                    let symbol =
                                        asset.split_once('.').map(|(_, s)| s).unwrap_or(asset);
                                    cfg.tokens.iter().find(|t| t.symbol == symbol).map(|t| {
                                        trc20
                                            .iter()
                                            .find(|(c, _)| c.eq_ignore_ascii_case(&t.contract))
                                            .map(|(_, n)| *n)
                                            .unwrap_or(0)
                                    })
                                }
                            }
                            Err(_) => None,
                        }
                    }
                    _ => None,
                },
                Chain::Solana => match (&self.nodes.solana, &self.cfg.solana) {
                    (Some(rpc), Some(cfg)) => {
                        let hot = book.address(cfg.hot_index)?;
                        let asset = rows.first().map(|r| r.asset.as_str()).unwrap_or("SOL.SOL");
                        if asset == "SOL.SOL" {
                            crate::chains::sol::balance(rpc.as_ref(), hot)
                                .await
                                .ok()
                                .map(|b| b as u128)
                        } else {
                            let symbol = asset.split_once('.').map(|(_, s)| s).unwrap_or(asset);
                            match cfg.tokens.iter().find(|t| t.symbol == symbol) {
                                Some(t) => match crate::chains::sol::ata(hot, &t.contract) {
                                    Ok(a) => {
                                        crate::chains::sol::token_account_balance(rpc.as_ref(), &a)
                                            .await
                                            .ok()
                                            .map(|b| b as u128)
                                    }
                                    Err(_) => None,
                                },
                                None => None,
                            }
                        }
                    }
                    _ => None,
                },
            };
            match have {
                Some(h) if h >= needed => return Some(book),
                None if last => return Some(book),
                _ if last => return Some(book),
                _ => {}
            }
        }
        None
    }

    /// Custody moves: consolidation of EVM/Tron/Solana deposit indexes into
    /// their own generation's hot address, and empty-generation reports.
    /// Nothing moves between generations.
    pub async fn moves_once(&self) -> anyhow::Result<()> {
        let books = self.books.read().await;
        for from in &books.custody {
            let Some(url) = from.vault.signer_url.as_deref() else {
                continue;
            };
            let signer = tss::HttpTss::new(url);
            let ctx = outbound::OutboundContext {
                submitter: &self.submitter,
                state: &self.state,
                params: &books.params,
                tss: &signer,
                cfg: &self.cfg.outbound,
            };
            let r = match from.chain {
                Chain::Bitcoin => match &self.nodes.bitcoin {
                    Some(rpc) => crate::moves::bitcoin(&ctx, rpc.as_ref(), from).await,
                    None => continue,
                },
                Chain::Ethereum | Chain::Bsc => {
                    match (self.evm_node(from.chain), self.evm_cfg(from.chain)) {
                        (Some(rpc), Some(cfg)) => {
                            crate::moves::evm(&ctx, rpc.as_ref(), from, cfg).await
                        }
                        _ => continue,
                    }
                }
                Chain::Tron => match (&self.nodes.tron, &self.cfg.tron) {
                    (Some(api), Some(cfg)) => {
                        crate::moves::tron(&ctx, api.as_ref(), from, cfg).await
                    }
                    _ => continue,
                },
                Chain::Solana => match (&self.nodes.solana, &self.cfg.solana) {
                    (Some(rpc), Some(cfg)) => {
                        crate::moves::solana(&ctx, rpc.as_ref(), from, cfg).await
                    }
                    _ => continue,
                },
            };
            if let Err(e) = r {
                tracing::warn!(error = %e, chain = from.chain.as_str(), gen = from.vault.gen, "custody move pass failed");
            }
        }
        // The network vault's own books: Ethereum and Tron payouts are paid
        // from the hot address (index 0) while deposits land on the users'
        // indexes, so the same consolidation runs here, signed by the
        // observers' threshold signer. A never-draining gen-0 book takes
        // only the consolidation path of each pass. Bitcoin needs none:
        // its batches spend any UTXO of the book.
        let ctx = outbound::OutboundContext {
            submitter: &self.submitter,
            state: &self.state,
            params: &books.params,
            tss: self.tss.as_ref(),
            cfg: &self.cfg.outbound,
        };
        if let (Some(from), Some(rpc), Some(cfg)) =
            (&books.ethereum, &self.nodes.ethereum, &self.cfg.ethereum)
        {
            if let Err(e) = crate::moves::evm(&ctx, rpc.as_ref(), from, cfg).await {
                tracing::warn!(error = %e, "network vault ethereum consolidation failed");
            }
        }
        if let (Some(from), Some(rpc), Some(cfg)) = (&books.bsc, &self.nodes.bsc, &self.cfg.bsc) {
            if let Err(e) = crate::moves::evm(&ctx, rpc.as_ref(), from, cfg).await {
                tracing::warn!(error = %e, "network vault bsc consolidation failed");
            }
        }
        if let (Some(from), Some(api), Some(cfg)) = (&books.tron, &self.nodes.tron, &self.cfg.tron)
        {
            if let Err(e) = crate::moves::tron(&ctx, api.as_ref(), from, cfg).await {
                tracing::warn!(error = %e, "network vault tron consolidation failed");
            }
        }
        if let (Some(from), Some(rpc), Some(cfg)) =
            (&books.solana, &self.nodes.solana, &self.cfg.solana)
        {
            if let Err(e) = crate::moves::solana(&ctx, rpc.as_ref(), from, cfg).await {
                tracing::warn!(error = %e, "network vault solana consolidation failed");
            }
        }
        Ok(())
    }

    /// Every open recovery row this observer can serve: the network
    /// vault's books signed by the observers' signer, a custody vault's
    /// active book signed by the client's.
    pub async fn recovery_once(&self) -> anyhow::Result<()> {
        let rows = self.rpc.recoveries().await?;
        if rows.is_empty() {
            return Ok(());
        }
        let books = self.books.read().await;
        for row in &rows {
            let family = row.chain.address_family();
            let book: Option<&AddressBook> = match row.custodian {
                None => match row.chain {
                    Chain::Bitcoin => None,
                    Chain::Ethereum => books.ethereum.as_ref(),
                    Chain::Bsc => books.bsc.as_ref(),
                    Chain::Tron => books.tron.as_ref(),
                    Chain::Solana => books.solana.as_ref(),
                },
                Some(c) => books.custody.iter().find(|b| {
                    b.vault.custodian == Some(c)
                        && b.chain.address_family() == family
                        && b.vault.is_active()
                }),
            };
            let Some(book) = book else {
                continue;
            };
            let signer;
            let tss: &dyn crate::tss::TssClient = match book.vault.signer_url.as_deref() {
                Some(url) => {
                    signer = crate::tss::HttpTss::new(url);
                    &signer
                }
                None => self.tss.as_ref(),
            };
            let ctx = outbound::OutboundContext {
                submitter: &self.submitter,
                state: &self.state,
                params: &books.params,
                tss,
                cfg: &self.cfg.outbound,
            };
            let r = match row.chain {
                Chain::Ethereum | Chain::Bsc => {
                    let served = (self.evm_node(row.chain), self.evm_cfg(row.chain));
                    let target = match row.evm_chain_id {
                        None => served.0.map(|rpc| crate::recovery::EvmTarget {
                            rpc: rpc.as_ref(),
                            cfg: served.1,
                        }),
                        Some(id) => {
                            // The served node when it is that chain, else an
                            // extra one from the config.
                            let served_id = match served.1 {
                                Some(c) if row.chain == Chain::Bsc => {
                                    Some(c.network.bsc_chain_id())
                                }
                                Some(c) => Some(c.network.eth_chain_id()),
                                None => None,
                            };
                            if served_id == Some(id) {
                                served.0.map(|rpc| crate::recovery::EvmTarget {
                                    rpc: rpc.as_ref(),
                                    cfg: served.1,
                                })
                            } else {
                                self.nodes
                                    .recovery_evm
                                    .iter()
                                    .find(|(cid, _)| *cid == id)
                                    .map(|(_, rpc)| crate::recovery::EvmTarget {
                                        rpc: rpc.as_ref(),
                                        cfg: None,
                                    })
                            }
                        }
                    };
                    match target {
                        Some(t) => crate::recovery::evm(&ctx, row, book, t).await,
                        None => {
                            tracing::debug!(id = row.id, chain_id = ?row.evm_chain_id, "no node for this recovery's chain");
                            continue;
                        }
                    }
                }
                Chain::Tron => match (&self.nodes.tron, &self.cfg.tron) {
                    (Some(api), Some(cfg)) => {
                        crate::recovery::tron(&ctx, row, book, api.as_ref(), cfg).await
                    }
                    _ => continue,
                },
                Chain::Solana => match (&self.nodes.solana, &self.cfg.solana) {
                    (Some(rpc), Some(cfg)) => {
                        crate::recovery::solana(&ctx, row, book, rpc.as_ref(), cfg).await
                    }
                    _ => continue,
                },
                Chain::Bitcoin => continue,
            };
            if let Err(e) = r {
                tracing::warn!(error = %e, id = row.id, chain = row.chain.as_str(), "recovery pass failed");
            }
        }
        Ok(())
    }

    pub async fn fees_once(&self) -> anyhow::Result<()> {
        if let (Some(rpc), Some(cfg)) = (&self.nodes.bitcoin, &self.cfg.bitcoin) {
            match fees::report_bitcoin(&self.submitter, rpc.as_ref(), cfg).await {
                Ok(r) => tracing::info!(sat_per_vb = r, "bitcoin fee reported"),
                Err(e) => tracing::warn!(error = %e, "bitcoin fee report failed"),
            }
        }
        if let (Some(rpc), Some(cfg)) = (&self.nodes.ethereum, &self.cfg.ethereum) {
            match fees::report_evm(&self.submitter, Chain::Ethereum, rpc.as_ref(), cfg).await {
                Ok(r) => tracing::info!(wei_per_gas = r, "ethereum fee reported"),
                Err(e) => tracing::warn!(error = %e, "ethereum fee report failed"),
            }
        }
        if let (Some(rpc), Some(cfg)) = (&self.nodes.bsc, &self.cfg.bsc) {
            match fees::report_evm(&self.submitter, Chain::Bsc, rpc.as_ref(), cfg).await {
                Ok(r) => tracing::info!(wei_per_gas = r, "bsc fee reported"),
                Err(e) => tracing::warn!(error = %e, "bsc fee report failed"),
            }
        }
        if let Some(cfg) = &self.cfg.tron {
            match fees::report_tron(&self.submitter, cfg).await {
                Ok(r) => tracing::info!(sun = r, "tron fee reported"),
                Err(e) => tracing::warn!(error = %e, "tron fee report failed"),
            }
        }
        if let Some(cfg) = &self.cfg.solana {
            match fees::report_solana(&self.submitter, cfg).await {
                Ok(r) => tracing::info!(lamports = r, "solana fee reported"),
                Err(e) => tracing::warn!(error = %e, "solana fee report failed"),
            }
        }
        Ok(())
    }

    /// Keep the chain's Bitcoin light client at the tip, and hand in any
    /// proof of conflicting consensus votes the node holds.
    pub async fn relay_once(&self) -> anyhow::Result<()> {
        if let Some(btc) = &self.nodes.bitcoin {
            match crate::relay::relay_bitcoin(&self.submitter, self.rpc.as_ref(), btc.as_ref())
                .await
            {
                Ok(Some(r)) => {
                    tracing::info!(
                        from = r.from,
                        headers = r.headers,
                        "bitcoin headers relayed"
                    )
                }
                Ok(None) => {}
                Err(e) => tracing::warn!(error = %e, "bitcoin header relay failed"),
            }
        }
        match crate::relay::report_faults(&self.submitter, self.rpc.as_ref()).await {
            Ok(0) => {}
            Ok(n) => tracing::warn!(proofs = n, "consensus fault proofs handed in"),
            Err(e) => tracing::warn!(error = %e, "consensus fault report failed"),
        }
        Ok(())
    }

    /// Run all loops until the process is stopped.
    pub async fn run(self: Arc<Self>) -> anyhow::Result<()> {
        self.sync_once().await?;
        let iv = self.cfg.intervals.clone();
        let sync = {
            let d = self.clone();
            tokio::spawn(async move {
                loop {
                    tokio::time::sleep(Duration::from_secs(iv.sync_secs.max(1))).await;
                    if let Err(e) = d.sync_once().await {
                        tracing::warn!(error = %e, "sync failed");
                    }
                }
            })
        };
        let deposits = {
            let d = self.clone();
            tokio::spawn(async move {
                let mut eth_scanner = EthScanner::default();
                let mut bsc_scanner = EthScanner::default();
                loop {
                    if let Err(e) = d.deposits_once(&mut eth_scanner, &mut bsc_scanner).await {
                        tracing::warn!(error = %e, "deposit pass failed");
                    }
                    tokio::time::sleep(Duration::from_secs(iv.deposits_secs.max(1))).await;
                }
            })
        };
        let outbound = {
            let d = self.clone();
            tokio::spawn(async move {
                loop {
                    if let Err(e) = d.outbound_once().await {
                        tracing::warn!(error = %e, "outbound pass failed");
                    }
                    tokio::time::sleep(Duration::from_secs(iv.outbound_secs.max(1))).await;
                }
            })
        };
        let fees = {
            let d = self.clone();
            tokio::spawn(async move {
                loop {
                    if let Err(e) = d.fees_once().await {
                        tracing::warn!(error = %e, "fee pass failed");
                    }
                    tokio::time::sleep(Duration::from_secs(iv.fees_secs.max(1))).await;
                }
            })
        };
        let relay = {
            let d = self.clone();
            tokio::spawn(async move {
                loop {
                    if let Err(e) = d.relay_once().await {
                        tracing::warn!(error = %e, "relay pass failed");
                    }
                    tokio::time::sleep(Duration::from_secs(iv.relay_secs.max(1))).await;
                }
            })
        };
        let moves = {
            let d = self.clone();
            tokio::spawn(async move {
                loop {
                    tokio::time::sleep(Duration::from_secs(iv.moves_secs.max(1))).await;
                    if let Err(e) = d.moves_once().await {
                        tracing::warn!(error = %e, "custody moves pass failed");
                    }
                }
            })
        };
        let recovery = {
            let d = self.clone();
            tokio::spawn(async move {
                loop {
                    tokio::time::sleep(Duration::from_secs(iv.recovery_secs.max(1))).await;
                    if let Err(e) = d.recovery_once().await {
                        tracing::warn!(error = %e, "recovery pass failed");
                    }
                }
            })
        };
        // Lightning (2026-09-10): register, report settled invoices,
        // pay assigned payouts; plus the invoice API for the marketplace.
        let lightning = {
            let d = self.clone();
            tokio::spawn(async move {
                let (Some(lnd), Some(cfg)) = (d.nodes.lnd.clone(), d.cfg.lightning.clone()) else {
                    std::future::pending::<()>().await;
                    return;
                };
                let worker = Arc::new(crate::lightning::LightningWorker {
                    lnd,
                    submitter: d.submitter.clone(),
                    state: d.state.clone(),
                    rpc: d.rpc.clone(),
                    invoice_expiry_secs: cfg.invoice_expiry_secs,
                });
                if let Some(listen) = cfg.api_listen.clone() {
                    let w = worker.clone();
                    tokio::spawn(async move {
                        if let Err(e) = crate::lightning::serve_api(&listen, w).await {
                            tracing::error!(error = %e, "lightning invoice API failed");
                        }
                    });
                }
                loop {
                    if let Err(e) = worker.register_once().await {
                        tracing::warn!(error = %e, "lightning register failed");
                    }
                    if let Err(e) = worker.deposits_once().await {
                        tracing::warn!(error = %e, "lightning deposit pass failed");
                    }
                    match d.rpc.lightning().await {
                        Ok(v) => {
                            let assignments = crate::lightning::parse_assignments(&v);
                            if let Err(e) = worker.payouts_once(&assignments).await {
                                tracing::warn!(error = %e, "lightning payout pass failed");
                            }
                        }
                        Err(e) => tracing::warn!(error = %e, "lightning assignments fetch failed"),
                    }
                    tokio::time::sleep(Duration::from_secs(cfg.poll_secs.max(1))).await;
                }
            })
        };
        tokio::select! {
            r = sync => r?,
            r = deposits => r?,
            r = outbound => r?,
            r = fees => r?,
            r = relay => r?,
            r = moves => r?,
            r = recovery => r?,
            r = lightning => r?,
            _ = tokio::signal::ctrl_c() => tracing::info!("stopping"),
        }
        Ok(())
    }
}
