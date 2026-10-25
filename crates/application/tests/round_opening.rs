// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
#![allow(clippy::expect_used)]
#![allow(clippy::panic)]

use std::{collections::HashMap, sync::Arc};

use async_trait::async_trait;
use ideapot_application::ports::constitution_store::{
    ConstitutionStoreError, ConstitutionStorePort,
};
use ideapot_application::ports::ledger::{LedgerReaderPort, LedgerWriterPort};
use ideapot_application::services::round_opening::{handle_open_round, OpenRoundInput};
use ideapot_application::testkit::fakes::make_in_memory_ledger;
use ideapot_application::{
    canonicalize, constitution_version, Constitution, ConstitutionGenesis, DomainEvent,
    EventHeader, EventWithMeta, FrozenPolicyInputs, RecordedDomainEvent,
};
use ideapot_domain::{default_constitution_0, REDUCER_VERSION};
use ideapot_kernel::canonical::Hash;
use ideapot_kernel::hashchain::{Actor, ActorKind};
use ideapot_kernel::{Decimal, Uuid};
use parking_lot::Mutex;

#[tokio::test]
async fn handle_open_round_appends_single_pinned_round_event() {
    let (writer, reader) = make_in_memory_ledger();
    let store = InMemoryConstitutionStore::new();
    let constitution_stream_id = Uuid::from_u128(0xC024);
    let round_id = Uuid::from_u128(0xA024);
    let seed = default_constitution_0();
    let pinned_hash = store.put(&seed).await.expect("store seed");
    seed_constitution_genesis(&writer, constitution_stream_id, pinned_hash).await;

    let result = handle_open_round(
        &writer,
        &reader,
        &store,
        OpenRoundInput {
            constitution_stream_id,
            round_id,
            command_id: Uuid::from_u128(0xD024),
            pinned_hash,
            frozen_inputs: FrozenPolicyInputs {
                blast_radius: Decimal::new(125, 2),
            },
            actor: system_actor(),
            event_id: Uuid::from_u128(2_024),
            recorded_at: 1_719_400_000_024,
        },
    )
    .await
    .expect("round opens");

    assert_eq!(result.new_version, 1);
    let events = reader
        .load_events(round_id)
        .await
        .expect("load round events");
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].header.stream_id, round_id);
    assert_eq!(events[0].header.payload, canonicalize(&events[0].event));
    match &events[0].event {
        DomainEvent::RoundOpened(round) => {
            assert_eq!(round.round_id, round_id);
            assert_eq!(round.constitution_version, pinned_hash);
            assert_eq!(
                constitution_version(&round.policy_slice.constitution),
                pinned_hash
            );
            assert_eq!(round.frozen_inputs.blast_radius, Decimal::new(125, 2));
        }
        other => panic!("expected RoundOpened, got {other:?}"),
    }
}

async fn seed_constitution_genesis(
    writer: &dyn LedgerWriterPort,
    constitution_stream_id: Uuid,
    seed_hash: Hash,
) {
    let event = DomainEvent::ConstitutionGenesis(ConstitutionGenesis {
        constitution_hash: seed_hash,
        public_key: [0x37; 32],
        signature: [0x53; 64],
        min_reducer_version: REDUCER_VERSION,
    });
    let payload = canonicalize(&event);
    let recorded = RecordedDomainEvent {
        header: EventHeader {
            schema_version: 1,
            event_id: Uuid::from_u128(1),
            causation_id: Uuid::from_u128(0xdead),
            correlation_id: Uuid::from_u128(0xdead),
            actor: system_actor(),
            recorded_at: 1_719_400_000_000,
            stream_id: constitution_stream_id,
            payload,
        },
        event,
    };
    writer
        .append(
            constitution_stream_id,
            Uuid::from_u128(0xC0DD),
            0,
            vec![EventWithMeta::from(recorded)],
        )
        .await
        .expect("seed constitution stream");
}

fn system_actor() -> Actor {
    Actor {
        kind: ActorKind::System,
        id: "round-open-test".to_owned(),
    }
}

#[derive(Clone, Default)]
struct InMemoryConstitutionStore {
    entries: Arc<Mutex<HashMap<Hash, Constitution>>>,
}

impl InMemoryConstitutionStore {
    fn new() -> Self {
        Self::default()
    }
}

#[async_trait]
impl ConstitutionStorePort for InMemoryConstitutionStore {
    async fn get(&self, hash: Hash) -> Result<Constitution, ConstitutionStoreError> {
        self.entries
            .lock()
            .get(&hash)
            .cloned()
            .ok_or(ConstitutionStoreError::Missing(hash))
    }

    async fn put(&self, constitution: &Constitution) -> Result<Hash, ConstitutionStoreError> {
        let hash = constitution_version(constitution);
        self.entries.lock().insert(hash, constitution.clone());
        Ok(hash)
    }
}
