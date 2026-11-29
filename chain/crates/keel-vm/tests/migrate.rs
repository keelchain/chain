//! Snapshot framing and the fixtures every build must keep reading: a
//! snapshot round-trips through its header, schemas outside
//! `BASELINE..=SCHEMA` are refused, and the checked-in snapshot of every
//! schema from the baseline to this build's loads here, brought forward by
//! the steps in `migrate.rs`.
#![allow(clippy::unwrap_used)]

use keel_actions::CHAIN_ID_DEVNET;
use keel_crypto::Keypair;
use keel_vm::{genesis::GenesisValidator, migrate, Genesis, State};
use std::path::PathBuf;

fn fixtures_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
}

fn genesis_state() -> State {
    let v = Keypair::from_seed(100);
    Genesis::devnet(
        CHAIN_ID_DEVNET,
        &[Keypair::from_seed(1).address()],
        vec![GenesisValidator {
            address: v.address(),
            consensus_key: v.address().0,
            bond: 0,
        }],
    )
    .build()
}

#[test]
fn snapshot_has_header_and_round_trips() {
    let state = genesis_state();
    let bytes = state.snapshot();
    let (schema, _) = migrate::split(&bytes);
    assert_eq!(schema, migrate::SCHEMA);
    let back = State::restore(&bytes).expect("round trip");
    assert_eq!(back.compute_hash(), state.compute_hash());
}

#[test]
fn other_schemas_are_refused() {
    let state = genesis_state();
    let payload = borsh::to_vec(&state.to_sections()).unwrap();
    let framed = |schema: u32| {
        let mut bytes = Vec::new();
        bytes.extend_from_slice(migrate::MAGIC);
        bytes.extend_from_slice(&schema.to_le_bytes());
        bytes.extend_from_slice(&payload);
        bytes
    };
    assert!(State::restore(&framed(migrate::SCHEMA)).is_some());
    assert!(State::restore(&framed(migrate::SCHEMA + 1)).is_none());
    assert!(State::restore(&framed(migrate::BASELINE - 1)).is_none());
    // Headerless bytes are schema 0: refused as well.
    assert!(State::restore(&payload).is_none());
}

/// One snapshot per schema, from the baseline to this build's. A fixture
/// is written once, the first time a build of its schema runs this test,
/// and never rewritten: the next build has to read the bytes the previous
/// one wrote. If the fixture of the current schema stops loading, the
/// layout changed without a schema bump and a step.
#[test]
fn every_schema_since_the_baseline_still_loads() {
    let name = |schema: u32| format!("snapshot-schema{schema}-devnet.bin");
    let current = fixtures_dir().join(name(migrate::SCHEMA));
    if !current.exists() {
        assert!(
            std::env::var_os("CI").is_none(),
            "{}: the recorded fixture is not in the repository; it is written on a developer's machine and committed",
            current.display()
        );
        std::fs::create_dir_all(fixtures_dir()).unwrap();
        std::fs::write(&current, genesis_state().snapshot()).unwrap();
    }
    for schema in migrate::BASELINE..=migrate::SCHEMA {
        let path = fixtures_dir().join(name(schema));
        let bytes = std::fs::read(&path).unwrap_or_else(|_| {
            panic!(
                "{} is missing: the snapshot of every schema since the baseline is kept",
                path.display()
            )
        });
        assert_eq!(migrate::split(&bytes).0, schema);
        let state = State::restore(&bytes).unwrap_or_else(|| {
            panic!(
                "{} no longer loads: a layout change needs a schema bump and a step in migrate.rs",
                path.display()
            )
        });
        assert!(state.ledger.audit().mismatches.is_empty());
        assert_eq!(state.chain_id, CHAIN_ID_DEVNET);
    }
    // Nothing from before the baseline is kept: no build reads it.
    for entry in std::fs::read_dir(fixtures_dir()).unwrap() {
        let file = entry.unwrap().file_name().to_string_lossy().to_string();
        if let Some(schema) = file
            .strip_prefix("snapshot-schema")
            .and_then(|rest| rest.split('-').next())
            .and_then(|n| n.parse::<u32>().ok())
        {
            assert!(
                (migrate::BASELINE..=migrate::SCHEMA).contains(&schema),
                "{file}: outside the schemas this build reads"
            );
        }
    }
}
