-- D45/D21: presence has zero judgment weight and remains outside the durable,
-- hash-chained event store. UNLOGGED is deliberate: crash truncation is honest.
-- AR-9's architectural label `0011_presence` maps to sequential migration 0006;
-- this immutable migration creates member_presence only. Future D53 health
-- presence requires its own next-free migration.
CREATE UNLOGGED TABLE member_presence (
    actor_id            TEXT NOT NULL,
    actor_kind          TEXT NOT NULL CHECK (actor_kind IN ('human', 'agent', 'system')),
    actor_name          TEXT NOT NULL,
    region_id           TEXT,
    presence_state      TEXT NOT NULL CHECK (
        presence_state IN ('viewing', 'active', 'ai_generating', 'away', 'stale_gone')
    ),
    last_heartbeat_at   BIGINT NOT NULL,
    PRIMARY KEY (actor_kind, actor_id)
);

CREATE INDEX member_presence_region_heartbeat_idx
    ON member_presence (region_id, last_heartbeat_at DESC);
