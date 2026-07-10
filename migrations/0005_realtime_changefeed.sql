-- Story 3.1: PostgreSQL LISTEN/NOTIFY is an id-only doorbell.
-- The event ledger remains the sole source of truth and replay buffer.

CREATE OR REPLACE FUNCTION notify_ideapot_event_change()
RETURNS TRIGGER
LANGUAGE plpgsql
AS $$
BEGIN
    PERFORM pg_notify('ideapot_events', NEW.sequence_number::text);
    RETURN NEW;
END;
$$;

DROP TRIGGER IF EXISTS events_changefeed_notify ON events;

CREATE TRIGGER events_changefeed_notify
AFTER INSERT ON events
FOR EACH ROW
EXECUTE FUNCTION notify_ideapot_event_change();
