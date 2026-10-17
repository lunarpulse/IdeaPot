-- Generic keyed projection snapshots, published with generation/checkpoint CAS.
CREATE TABLE projection_state_versions (
    projection_name TEXT PRIMARY KEY,
    -- NUMERIC preserves the full unsigned generation range of the port contract.
    generation NUMERIC(20, 0) NOT NULL DEFAULT 0
        CHECK (generation >= 0 AND generation <= 18446744073709551615),
    checkpoint BIGINT NOT NULL DEFAULT 0 CHECK (checkpoint >= 0)
);

CREATE TABLE projection_state_entries (
    projection_name TEXT NOT NULL REFERENCES projection_state_versions(projection_name),
    state_key TEXT NOT NULL,
    state BYTEA NOT NULL,
    PRIMARY KEY (projection_name, state_key)
);
