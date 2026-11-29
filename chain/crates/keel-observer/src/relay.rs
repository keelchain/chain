//! What an observer hands to the chain that proves itself, so one honest
//! observer is enough and no quorum is asked:
//!
//! - **Bitcoin headers** (`RelayBtcHeaders`). The chain's light client
//!   starts at a checkpoint and has to be told about every block since.
//!   Each pass compares its tip with this observer's Bitcoin node and
//!   sends what is missing. When the two disagree at the chain's tip
//!   height, Bitcoin has reorganised: the pass sends the headers from
//!   below the fork, and the chain keeps the branch with more work.
//! - **Consensus faults** (`ReportConsensusFault`). The node keeps the
//!   proof of any validator's conflicting votes; this hands it in.

use crate::{
    chains::btc::{self, BitcoinRpc},
    rpc::{SttRpc, Submitter},
};
use keel_actions::Action;
use serde_json::json;

/// Headers per relay (`keel_lc_btc::MAX_RELAY_HEADERS`).
pub const MAX_HEADERS: u64 = 288;
/// How far below the chain's tip a relay starts after a reorganisation
/// (`keel_lc_btc::REORG_DEPTH`, less the tip itself).
pub const REORG_REACH: u64 = 99;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Relay {
    /// Height of the first header sent.
    pub from: u64,
    pub headers: u64,
}

/// The heights to send: from just above the chain's tip when this node
/// agrees with it, else from below the fork. `None` when there is nothing
/// new.
pub fn plan(
    checkpoint_height: u64,
    chain_tip: u64,
    agrees_at_tip: bool,
    node_tip: u64,
) -> Option<(u64, u64)> {
    let from = if agrees_at_tip {
        chain_tip + 1
    } else {
        chain_tip
            .saturating_sub(REORG_REACH)
            .max(checkpoint_height + 1)
    };
    // After a reorganisation the branch must be longer than the one it
    // replaces before it is worth sending.
    if node_tip < from || (!agrees_at_tip && node_tip <= chain_tip) {
        return None;
    }
    Some((from, node_tip.min(from + MAX_HEADERS - 1)))
}

pub async fn relay_bitcoin(
    submitter: &Submitter,
    keel: &dyn SttRpc,
    node: &dyn BitcoinRpc,
) -> anyhow::Result<Option<Relay>> {
    let Some(view) = keel.btc_view().await? else {
        return Ok(None);
    };
    let node_tip = btc::block_count(node).await?;
    let agrees = if node_tip >= view.tip_height {
        node.call("getblockhash", json!([view.tip_height]))
            .await?
            .as_str()
            .is_some_and(|h| h.eq_ignore_ascii_case(&view.tip_hash))
    } else {
        // This node is behind the chain's view: nothing to add.
        return Ok(None);
    };
    let Some((from, to)) = plan(view.checkpoint_height, view.tip_height, agrees, node_tip) else {
        return Ok(None);
    };
    let headers = btc::headers(node, from, to).await?;
    let sent = headers.len() as u64;
    let res = submitter
        .submit(None, Action::RelayBtcHeaders { headers })
        .await?;
    if !res.admitted {
        anyhow::bail!(
            "relay from {from} refused: {}",
            res.error.unwrap_or_default()
        );
    }
    Ok(Some(Relay {
        from,
        headers: sent,
    }))
}

/// Hand in every proof the node holds. Returns how many were admitted.
pub async fn report_faults(submitter: &Submitter, keel: &dyn SttRpc) -> anyhow::Result<usize> {
    let mut admitted = 0;
    for evidence in keel.consensus_faults().await? {
        let res = submitter
            .submit(None, Action::ReportConsensusFault { evidence })
            .await?;
        if res.admitted && res.tx_id.is_some() {
            admitted += 1;
        }
    }
    Ok(admitted)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plans_the_next_headers_and_steps_back_on_a_reorganisation() {
        // In step: nothing. Behind: the missing blocks, at most one relay's
        // worth.
        assert_eq!(plan(100, 500, true, 500), None);
        assert_eq!(plan(100, 500, true, 503), Some((501, 503)));
        assert_eq!(plan(100, 500, true, 5_000), Some((501, 788)));
        // Reorganised and the new branch is not longer yet: wait.
        assert_eq!(plan(100, 500, false, 500), None);
        // Longer: send from below the fork, never from below the
        // checkpoint, whose header the chain already holds.
        assert_eq!(plan(100, 500, false, 501), Some((401, 501)));
        assert_eq!(plan(450, 500, false, 501), Some((451, 501)));
        assert_eq!(plan(100, 500, false, 9_000), Some((401, 688)));
    }
}
