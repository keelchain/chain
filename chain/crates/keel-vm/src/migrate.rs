//! Snapshots and how a new build reads an older one.
//!
//! A snapshot on disk is `b"KEEL" | u32 schema (little endian) |
//! borsh(Sections)`: one section per field of `State`, each the Borsh bytes
//! of that field (`state.rs`).
//!
//! **The rule.** A build reads every schema from [`BASELINE`] up to its own
//! [`SCHEMA`], and refuses anything else. When the layout of anything
//! inside `State` changes:
//!
//! 1. bump `SCHEMA`;
//! 2. append one [`Step`] to [`STEPS`] that turns the sections of the
//!    previous schema into the new one's. The step decodes the section it
//!    concerns with a copy of the old type kept beside it (a `mod vN`
//!    here), builds the new value and writes the section back. Sections it
//!    does not name pass through untouched;
//! 3. keep the previous schema's fixture under `tests/fixtures/` and add
//!    the new one (`tests/migrate.rs` writes it): every fixture from the
//!    baseline on must load in every later build.
//!
//! Two changes need no step, only the bump: a new field of `State` (a
//! snapshot without that section gives the field its default), and
//! nothing else. Appending a field inside a module's struct does need a
//! step, because Borsh has no optional tail.
//!
//! A step must be a pure function of the old sections: no clock, no
//! randomness, no map with unordered iteration. Every node runs it on the
//! same snapshot and must get the same state.
//!
//! What a step cannot do is change what past blocks did. Behaviour changes
//! are gated on an activation height (`gov::feature_active`); see
//! `docs/dev-rules.md`.

use crate::state::{Sections, State};
use borsh::BorshDeserialize;

/// Current snapshot schema.
pub const SCHEMA: u32 = 22;

/// The oldest schema this build reads. It moves only when a network is
/// restarted from genesis; on a network that is never restarted it never
/// moves.
pub const BASELINE: u32 = 21;

/// Turns the sections of one schema into the next one's, in place. `None`
/// when the old sections are not what the step expects.
pub type Step = fn(&mut Sections) -> Option<()>;

/// `STEPS[i]` takes schema `BASELINE + i` to `BASELINE + i + 1`, so there
/// are exactly `SCHEMA - BASELINE` of them.
pub const STEPS: &[Step] = &[v21_to_v22];

/// Schema 22 adds three fields to `State` (`btc_tail`, `faults`,
/// `deposit_caps`) and changes no section that existed. A snapshot without
/// them starts all three empty: nothing is queued under the deposit cap,
/// the header tail refills from the next relayed header, and the validator
/// set of the running epoch goes on record at the next epoch boundary.
fn v21_to_v22(_: &mut Sections) -> Option<()> {
    Some(())
}

const _: () = assert!(STEPS.len() == (SCHEMA - BASELINE) as usize);

/// Magic prefix of a versioned snapshot.
pub const MAGIC: &[u8; 4] = b"KEEL";

/// Splits a snapshot into `(schema, payload)`. Headerless bytes are schema 0.
pub fn split(bytes: &[u8]) -> (u32, &[u8]) {
    if bytes.len() >= 8 && &bytes[..4] == MAGIC {
        let schema = u32::from_le_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]);
        (schema, &bytes[8..])
    } else {
        (0, bytes)
    }
}

/// Prefixes a payload with the current header.
pub fn frame(payload: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(payload.len() + 8);
    out.extend_from_slice(MAGIC);
    out.extend_from_slice(&SCHEMA.to_le_bytes());
    out.extend_from_slice(payload);
    out
}

/// Why a snapshot cannot be read by this build.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unreadable {
    /// Written by a build older than the baseline: no step reaches it.
    TooOld { schema: u32 },
    /// Written by a newer build. Running on would mean rewinding to an
    /// older snapshot and re-deciding blocks under older rules.
    TooNew { schema: u32 },
    /// The schema is one this build reads, and the bytes do not decode.
    Corrupt { schema: u32 },
}

impl std::fmt::Display for Unreadable {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Unreadable::TooOld { schema } => write!(
                f,
                "snapshot schema {schema} is older than this build reads ({BASELINE} to {SCHEMA})"
            ),
            Unreadable::TooNew { schema } => write!(
                f,
                "snapshot schema {schema} was written by a newer build (this one reads {BASELINE} to {SCHEMA}): install that build"
            ),
            Unreadable::Corrupt { schema } => {
                write!(f, "snapshot of schema {schema} does not decode")
            }
        }
    }
}

/// The state a snapshot of `schema` holds, brought to this build's layout.
pub fn read(schema: u32, payload: &[u8]) -> Result<State, Unreadable> {
    read_with(STEPS, BASELINE, schema, payload)
}

/// `read` over an explicit chain of steps starting at `baseline`, so the
/// machinery is testable with steps of its own.
pub fn read_with(
    steps: &[Step],
    baseline: u32,
    schema: u32,
    payload: &[u8],
) -> Result<State, Unreadable> {
    let current = baseline + steps.len() as u32;
    if schema < baseline {
        return Err(Unreadable::TooOld { schema });
    }
    if schema > current {
        return Err(Unreadable::TooNew { schema });
    }
    let corrupt = Unreadable::Corrupt { schema };
    let mut sections = Sections::try_from_slice(payload).map_err(|_| corrupt)?;
    for step in &steps[(schema - baseline) as usize..] {
        step(&mut sections).ok_or(corrupt)?;
    }
    State::from_sections(sections).ok_or(corrupt)
}

/// The state a snapshot holds, or `None` when this build cannot read it.
pub fn upgrade(schema: u32, payload: &[u8]) -> Option<State> {
    read(schema, payload).ok()
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn frame_and_split_round_trip() {
        let framed = frame(&[9, 9]);
        let (s, p) = split(&framed);
        assert_eq!((s, p), (SCHEMA, &[9u8, 9][..]));
        assert_eq!(split(&[1, 2, 3]).0, 0);
    }

    #[test]
    fn only_the_schemas_from_the_baseline_to_this_one_are_read() {
        let payload = borsh::to_vec(&State::default().to_sections()).unwrap();
        assert!(read(SCHEMA, &payload).is_ok());
        assert_eq!(
            read(SCHEMA + 1, &payload).unwrap_err(),
            Unreadable::TooNew { schema: SCHEMA + 1 }
        );
        assert_eq!(
            read(BASELINE - 1, &payload).unwrap_err(),
            Unreadable::TooOld {
                schema: BASELINE - 1
            }
        );
        assert_eq!(
            read(SCHEMA, &[1, 2, 3]).unwrap_err(),
            Unreadable::Corrupt { schema: SCHEMA }
        );
    }

    // ---- the machinery, with steps of its own ----
    //
    // A layout change as it will be written: schema 7 kept `height` as a
    // u32; schema 8 widened it to the u64 `State` has; schema 9 added the
    // `paused` map (a new field of `State`: no work, only the bump).

    fn widen_height(sections: &mut Sections) -> Option<()> {
        let old = u32::try_from_slice(sections.get("height")?).ok()?;
        sections.insert("height".into(), borsh::to_vec(&u64::from(old)).ok()?);
        Some(())
    }
    fn nothing_to_do(_: &mut Sections) -> Option<()> {
        Some(())
    }
    const DRILL: &[Step] = &[widen_height, nothing_to_do];

    fn schema7() -> Vec<u8> {
        let mut state = State {
            chain_id: 3,
            ..State::default()
        };
        state.paused.insert("markets".into(), 9);
        let mut sections = state.to_sections();
        sections.insert("height".into(), borsh::to_vec(&41u32).unwrap());
        // Schema 7 had no `paused` section at all.
        sections.remove("paused");
        borsh::to_vec(&sections).unwrap()
    }

    #[test]
    fn an_old_snapshot_is_brought_forward_step_by_step() {
        let state = read_with(DRILL, 7, 7, &schema7()).unwrap();
        assert_eq!((state.chain_id, state.height), (3, 41));
        // The section the old schema did not have is the field's default.
        assert!(state.paused.is_empty());
        // The same bytes read as schema 8 skip the first step, so the
        // 4-byte height no longer decodes as a u64: refused, not guessed.
        assert_eq!(
            read_with(DRILL, 7, 8, &schema7()).unwrap_err(),
            Unreadable::Corrupt { schema: 8 }
        );
        // Bringing it forward twice gives the same state: steps are pure.
        let again = read_with(DRILL, 7, 7, &schema7()).unwrap();
        assert_eq!(again.compute_hash(), state.compute_hash());
    }

    #[test]
    fn a_section_that_is_not_a_field_of_the_state_is_refused() {
        let mut sections = State::default().to_sections();
        sections.insert("left_over".into(), vec![1]);
        let payload = borsh::to_vec(&sections).unwrap();
        assert_eq!(
            read(SCHEMA, &payload).unwrap_err(),
            Unreadable::Corrupt { schema: SCHEMA }
        );
    }
}
