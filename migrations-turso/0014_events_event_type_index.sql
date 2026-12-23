-- Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
-- The workbench snapshot finds the streams linked to a topic with
-- `event_type = 'ArtifactLinkedToTopic'`; without this index that lookup scans
-- every event once per topic read (17.4). Re-runnable on an upgraded file.
CREATE INDEX IF NOT EXISTS idx_events_type_stream ON events(event_type, stream_id);
