-- Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
-- Story 2.7 (Q1=C): the topic·access·AI projection family joins the unified
-- ProjectionStorePort version store. A tracer-era checkpoint that actually
-- advanced (ledger_position > 0) migrates into `projection_state_versions`
-- under the reserved name 'topic_projection'; a fresh database's seeded
-- checkpoint 0 equals the unpublished version (0, 0), which the adapter
-- materializes on first read, so nothing is seeded for it. The singleton
-- retires either way.
INSERT INTO projection_state_versions (projection_name, generation, checkpoint)
SELECT 'topic_projection', 0, ledger_position
FROM topic_projection_checkpoint
WHERE singleton = TRUE AND ledger_position > 0
ON CONFLICT (projection_name) DO NOTHING;

DROP TABLE topic_projection_checkpoint;
