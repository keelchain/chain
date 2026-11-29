//! Evidence that a validator signed two things it may never sign together,
//! in a form the state machine can check without naming a consensus type.
//!
//! Three faults count, the three the engine itself reports: two notarize
//! votes for different blocks in one view, two finalize votes for different
//! blocks in one view, and a nullify vote with a finalize vote in one view.
//! Each is two signatures by one consensus key, so the evidence proves
//! itself to anyone who knows the validator set of that epoch.
//!
//! Evidence bytes are one tag byte ([`NOTARIZE`], [`FINALIZE`] or
//! [`NULLIFY_FINALIZE`]) followed by the engine's encoding of the pair.

use crate::types::{Activity, Digest, PublicKey, Scheme, NAMESPACE};
use commonware_codec::{DecodeExt as _, Encode as _};
use commonware_consensus::{
    simplex::types::{Attributable, ConflictingFinalize, ConflictingNotarize, NullifyFinalize},
    Epochable, Viewable,
};
use commonware_cryptography::{Hasher as _, Sha256};
use commonware_parallel::Sequential;
use commonware_utils::ordered::Set;

pub const NOTARIZE: u8 = 1;
pub const FINALIZE: u8 = 2;
pub const NULLIFY_FINALIZE: u8 = 3;

/// Evidence longer than this is refused unread.
pub const MAX_EVIDENCE_BYTES: usize = 1_024;

/// A proven fault: who, and where in the consensus history.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fault {
    pub epoch: u64,
    pub view: u64,
    /// The consensus key that signed both votes.
    pub signer: [u8; 32],
    pub kind: &'static str,
}

/// The evidence bytes for an activity the engine reported, or `None` when
/// the activity is not a fault.
pub fn evidence(activity: &Activity) -> Option<Vec<u8>> {
    let (tag, body) = match activity {
        Activity::ConflictingNotarize(c) => (NOTARIZE, c.encode()),
        Activity::ConflictingFinalize(c) => (FINALIZE, c.encode()),
        Activity::NullifyFinalize(c) => (NULLIFY_FINALIZE, c.encode()),
        _ => return None,
    };
    let mut out = Vec::with_capacity(body.len() + 1);
    out.push(tag);
    out.extend_from_slice(&body);
    Some(out)
}

/// The epoch evidence speaks of, without checking it: what the caller
/// needs to look up that epoch's validators.
pub fn epoch_of(evidence: &[u8]) -> Option<u64> {
    parse(evidence).map(|p| p.epoch)
}

/// The verifier asks for randomness to blind a batch of signatures. Every
/// node must reach the same verdict on the same bytes, so the stream is
/// derived from the evidence itself: fixed for given evidence, and not
/// something its author can choose freely.
struct Blinding {
    seed: Digest,
    counter: u64,
}

impl Blinding {
    fn of(seed: &Digest) -> Self {
        Self {
            seed: *seed,
            counter: 0,
        }
    }
}

impl rand_core::TryRng for Blinding {
    type Error = std::convert::Infallible;

    fn try_next_u32(&mut self) -> Result<u32, Self::Error> {
        let mut b = [0u8; 4];
        self.try_fill_bytes(&mut b)?;
        Ok(u32::from_le_bytes(b))
    }

    fn try_next_u64(&mut self) -> Result<u64, Self::Error> {
        let mut b = [0u8; 8];
        self.try_fill_bytes(&mut b)?;
        Ok(u64::from_le_bytes(b))
    }

    fn try_fill_bytes(&mut self, dst: &mut [u8]) -> Result<(), Self::Error> {
        for chunk in dst.chunks_mut(32) {
            let block = Sha256::hash(&[self.seed.as_ref(), &self.counter.to_le_bytes()]);
            self.counter += 1;
            chunk.copy_from_slice(&block.as_ref()[..chunk.len()]);
        }
        Ok(())
    }
}

impl rand_core::TryCryptoRng for Blinding {}

struct Parsed {
    epoch: u64,
    view: u64,
    signer: u32,
    kind: &'static str,
    verify: Box<dyn Fn(&Scheme) -> bool>,
}

fn parse(evidence: &[u8]) -> Option<Parsed> {
    if evidence.len() > MAX_EVIDENCE_BYTES {
        return None;
    }
    let (tag, body) = evidence.split_first()?;
    let seed = Sha256::hash(&[evidence]);
    Some(match *tag {
        NOTARIZE => {
            let c = ConflictingNotarize::<Scheme, Digest>::decode(body).ok()?;
            Parsed {
                epoch: c.epoch().get(),
                view: c.view().get(),
                signer: c.signer().get(),
                kind: "two notarize votes",
                verify: Box::new(move |s| c.verify(&mut Blinding::of(&seed), s, &Sequential)),
            }
        }
        FINALIZE => {
            let c = ConflictingFinalize::<Scheme, Digest>::decode(body).ok()?;
            Parsed {
                epoch: c.epoch().get(),
                view: c.view().get(),
                signer: c.signer().get(),
                kind: "two finalize votes",
                verify: Box::new(move |s| c.verify(&mut Blinding::of(&seed), s, &Sequential)),
            }
        }
        NULLIFY_FINALIZE => {
            let c = NullifyFinalize::<Scheme, Digest>::decode(body).ok()?;
            Parsed {
                epoch: c.epoch().get(),
                view: c.view().get(),
                signer: c.signer().get(),
                kind: "nullify and finalize votes",
                verify: Box::new(move |s| c.verify(&mut Blinding::of(&seed), s, &Sequential)),
            }
        }
        _ => return None,
    })
}

/// Checks evidence against the validators of its epoch (their consensus
/// keys, in any order). `Some` only when the bytes decode, the two votes
/// differ, and both carry a valid signature of the same validator.
pub fn check(evidence: &[u8], validators: &[[u8; 32]]) -> Option<Fault> {
    let parsed = parse(evidence)?;
    let mut keys = Vec::with_capacity(validators.len());
    for v in validators {
        keys.push(PublicKey::try_from(v.as_slice()).ok()?);
    }
    let set: Set<PublicKey> = Set::from_iter_dedup(keys);
    let signer = set.iter().nth(parsed.signer as usize)?;
    let mut raw = [0u8; 32];
    raw.copy_from_slice(signer.as_ref());
    let scheme = Scheme::verifier(NAMESPACE, set.clone());
    (parsed.verify)(&scheme).then_some(Fault {
        epoch: parsed.epoch,
        view: parsed.view,
        signer: raw,
        kind: parsed.kind,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::PrivateKey;
    use commonware_consensus::{
        simplex::types::{Finalize, Notarize, Nullify, Proposal},
        types::{Epoch, Round, View},
    };
    use commonware_cryptography::{Sha256, Signer as _};

    fn keys(n: u8) -> Vec<PrivateKey> {
        (1..=n)
            .map(|i| crate::types::private_key_from_secret(&[i; 32]).unwrap())
            .collect()
    }

    fn raw(k: &PrivateKey) -> [u8; 32] {
        let mut out = [0u8; 32];
        out.copy_from_slice(k.public_key().as_ref());
        out
    }

    fn scheme(all: &[PrivateKey], me: &PrivateKey) -> Scheme {
        let set = Set::from_iter_dedup(all.iter().map(|k| k.public_key()));
        Scheme::signer(NAMESPACE, set, me.clone()).unwrap()
    }

    fn proposal(epoch: u64, view: u64, salt: u8) -> Proposal<Digest> {
        Proposal::new(
            Round::new(Epoch::new(epoch), View::new(view)),
            View::new(view - 1),
            Sha256::hash(&[&[salt]]),
        )
    }

    #[test]
    fn each_fault_proves_itself_and_names_the_signer() {
        let all = keys(4);
        let set: Vec<[u8; 32]> = all.iter().map(raw).collect();
        for me in &all {
            let s = scheme(&all, me);
            let n = Activity::ConflictingNotarize(ConflictingNotarize::new(
                Notarize::sign(&s, proposal(3, 9, 1)).unwrap(),
                Notarize::sign(&s, proposal(3, 9, 2)).unwrap(),
            ));
            let f = Activity::ConflictingFinalize(ConflictingFinalize::new(
                Finalize::sign(&s, proposal(3, 9, 1)).unwrap(),
                Finalize::sign(&s, proposal(3, 9, 2)).unwrap(),
            ));
            let nf = Activity::NullifyFinalize(NullifyFinalize::new(
                Nullify::sign::<Digest>(&s, Round::new(Epoch::new(3), View::new(9))).unwrap(),
                Finalize::sign(&s, proposal(3, 9, 1)).unwrap(),
            ));
            for a in [n, f, nf] {
                let bytes = evidence(&a).unwrap();
                assert_eq!(epoch_of(&bytes), Some(3));
                let fault = check(&bytes, &set).unwrap();
                assert_eq!((fault.epoch, fault.view), (3, 9));
                assert_eq!(fault.signer, raw(me));
                // The order the validators are given in does not matter.
                let mut reversed = set.clone();
                reversed.reverse();
                assert_eq!(check(&bytes, &reversed), Some(fault));
            }
        }
    }

    #[test]
    fn evidence_that_proves_nothing_is_refused() {
        let all = keys(4);
        let set: Vec<[u8; 32]> = all.iter().map(raw).collect();
        let s = scheme(&all, &all[0]);
        let good = evidence(&Activity::ConflictingNotarize(ConflictingNotarize::new(
            Notarize::sign(&s, proposal(3, 9, 1)).unwrap(),
            Notarize::sign(&s, proposal(3, 9, 2)).unwrap(),
        )))
        .unwrap();
        assert!(check(&good, &set).is_some());
        // Against another validator set the signature is someone else's.
        let others: Vec<[u8; 32]> = keys(8)[4..].iter().map(raw).collect();
        assert_eq!(check(&good, &others), None);
        // Any flipped byte breaks the proof.
        for i in 1..good.len() {
            let mut bad = good.clone();
            bad[i] ^= 1;
            assert_eq!(check(&bad, &set), None, "byte {i}");
        }
        // An honest vote is not a fault, nor are stray bytes.
        let vote = Activity::Notarize(Notarize::sign(&s, proposal(3, 9, 1)).unwrap());
        assert_eq!(evidence(&vote), None);
        assert_eq!(check(&[], &set), None);
        assert_eq!(check(&[NOTARIZE], &set), None);
        assert_eq!(check(&[9, 0, 0], &set), None);
        assert_eq!(check(&vec![NOTARIZE; MAX_EVIDENCE_BYTES + 1], &set), None);
    }
}

/// Builds evidence from a key, for tests of the code that consumes it: a
/// validator's two notarize votes for different blocks in one view.
#[doc(hidden)]
pub mod testing {
    use super::*;
    use commonware_consensus::{
        simplex::types::{Notarize, Proposal},
        types::{Epoch, Round, View},
    };

    pub fn double_vote(
        secret: &[u8; 32],
        validators: &[[u8; 32]],
        epoch: u64,
        view: u64,
    ) -> Option<Vec<u8>> {
        let key = crate::types::private_key_from_secret(secret)?;
        let mut keys = Vec::new();
        for v in validators {
            keys.push(PublicKey::try_from(v.as_slice()).ok()?);
        }
        let scheme = Scheme::signer(NAMESPACE, Set::from_iter_dedup(keys), key)?;
        let vote = |salt: u8| {
            Notarize::sign(
                &scheme,
                Proposal::new(
                    Round::new(Epoch::new(epoch), View::new(view)),
                    View::new(view.saturating_sub(1)),
                    Sha256::hash(&[&[salt]]),
                ),
            )
        };
        evidence(&Activity::ConflictingNotarize(ConflictingNotarize::new(
            vote(1)?,
            vote(2)?,
        )))
    }
}
