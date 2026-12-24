-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- Events of a module: numbered without gaps for each subject, written with the change they are
-- about, and delivered in order. A receiver notes the last event of each subject it has handled.

-- The numbers of a subject only go up, one by one.
CREATE FUNCTION kit.guard_subject() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF NEW.subject <> OLD.subject OR NEW.sequence <> OLD.sequence + 1 THEN
        RAISE EXCEPTION 'number of an event out of order' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;

-- An event never changes, and stays until every subscriber has it and at least 7 days.
CREATE FUNCTION kit.guard_event() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    wanted boolean;
BEGIN
    IF TG_OP = 'UPDATE' THEN
        RAISE EXCEPTION 'an event does not change' USING ERRCODE = 'WC003';
    END IF;
    EXECUTE format('SELECT EXISTS (SELECT FROM %I.kit_deliveries AS d
        WHERE d.subject = $1 AND d.passed < $2 AND d.wanted >= $2)', TG_TABLE_SCHEMA)
        INTO wanted USING OLD.subject, OLD.sequence;
    IF wanted OR OLD.at > transaction_timestamp() - interval '7 days' THEN
        RAISE EXCEPTION 'event is still kept' USING ERRCODE = 'WC003';
    END IF;
    RETURN OLD;
END;
$$;

-- What a subscriber has got is never taken back.
CREATE FUNCTION kit.guard_delivery() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF (NEW.subscriber, NEW.subject) IS DISTINCT FROM (OLD.subscriber, OLD.subject)
        OR NEW.passed < OLD.passed OR NEW.wanted < OLD.wanted OR NEW.fence < OLD.fence THEN
        RAISE EXCEPTION 'delivery goes back' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;

-- An event that was handled is never handled again.
CREATE FUNCTION kit.guard_inbox() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF (NEW.source, NEW.subject) IS DISTINCT FROM (OLD.source, OLD.subject)
        OR NEW.sequence <= OLD.sequence THEN
        RAISE EXCEPTION 'event was handled already' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;

CREATE FUNCTION kit.equip_events(module text) RETURNS void
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    -- An entity ID, a UUID, a business day also of one currency, or a word with a number such as
    -- block:7. Never a name or a number of a person.
    subject_form constant text := '^([a-z]{3}_[0-9a-z]{26}'
        || '|[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}'
        || '|([A-Z]{3}:)?[0-9]{4}-[0-9]{2}-[0-9]{2}|[a-z]{1,20}:[0-9]{1,19})$';
BEGIN
    EXECUTE format($sql$
        CREATE TABLE %1$I.kit_subjects (
            subject text PRIMARY KEY CHECK (subject ~ %2$L),
            sequence bigint NOT NULL CHECK (sequence >= 1),
            cause_id uuid NOT NULL
        );
        COMMENT ON TABLE %1$I.kit_subjects IS 'Number of the last event of each subject.';
        SELECT kit.keep('%1$I.kit_subjects', 'state');
        CREATE TRIGGER kit_guard BEFORE UPDATE ON %1$I.kit_subjects
            FOR EACH ROW EXECUTE FUNCTION kit.guard_subject();
        ALTER TABLE %1$I.kit_subjects ENABLE ALWAYS TRIGGER kit_guard;

        CREATE TABLE %1$I.kit_outbox (
            id uuid PRIMARY KEY DEFAULT uuidv7(),
            kind text NOT NULL
                CHECK (kind ~ '^[a-z][a-z-]{0,39}[.][a-z][A-Za-z0-9]{0,59}[.]v[1-9][0-9]{0,2}$'),
            subject text NOT NULL REFERENCES %1$I.kit_subjects (subject),
            sequence bigint NOT NULL,
            at timestamptz NOT NULL DEFAULT transaction_timestamp(),
            trace bytea NOT NULL CHECK (octet_length(trace) = 16),
            data text NOT NULL CHECK (data IS JSON OBJECT AND octet_length(data) <= 65536),
            cause_id uuid NOT NULL,
            CONSTRAINT kit_outbox_order UNIQUE (subject, sequence)
        );
        COMMENT ON TABLE %1$I.kit_outbox IS 'Events of this module, until their time is over.';
        CREATE INDEX kit_outbox_past ON %1$I.kit_outbox (at);
        SELECT kit.keep('%1$I.kit_outbox', 'passing');
        CREATE TRIGGER kit_guard BEFORE UPDATE OR DELETE ON %1$I.kit_outbox
            FOR EACH ROW EXECUTE FUNCTION kit.guard_event();
        ALTER TABLE %1$I.kit_outbox ENABLE ALWAYS TRIGGER kit_guard;

        CREATE TABLE %1$I.kit_deliveries (
            subscriber text NOT NULL CHECK (subscriber ~ '^[a-z][a-z0-9_-]{0,39}$'),
            subject text NOT NULL REFERENCES %1$I.kit_subjects (subject),
            wanted bigint NOT NULL,
            passed bigint NOT NULL DEFAULT 0,
            state text NOT NULL DEFAULT 'open' CHECK (state IN ('open', 'failed')),
            attempts integer NOT NULL DEFAULT 0 CHECK (attempts >= 0),
            fence bigint NOT NULL DEFAULT 0,
            due_at timestamptz NOT NULL DEFAULT '-infinity',
            event_id uuid,
            kind text,
            reason text CHECK (reason ~ '^[a-z][a-z0-9_]{0,63}$'),
            failed_at timestamptz,
            cause_id uuid NOT NULL,
            PRIMARY KEY (subscriber, subject),
            CHECK (passed >= 0 AND passed <= wanted),
            CHECK ((state = 'failed') = (failed_at IS NOT NULL)),
            CHECK (state = 'open' OR reason IS NOT NULL)
        );
        COMMENT ON TABLE %1$I.kit_deliveries IS
            'How far the events of each subject have reached each subscriber.';
        CREATE INDEX kit_deliveries_due ON %1$I.kit_deliveries (due_at)
            WHERE state = 'open' AND passed < wanted;
        CREATE INDEX kit_deliveries_failed ON %1$I.kit_deliveries (subscriber, subject)
            WHERE state = 'failed';
        CREATE INDEX kit_deliveries_subject ON %1$I.kit_deliveries (subject);
        SELECT kit.keep('%1$I.kit_deliveries', 'state');
        CREATE TRIGGER kit_guard BEFORE UPDATE ON %1$I.kit_deliveries
            FOR EACH ROW EXECUTE FUNCTION kit.guard_delivery();
        ALTER TABLE %1$I.kit_deliveries ENABLE ALWAYS TRIGGER kit_guard;

        CREATE TABLE %1$I.kit_inbox (
            source text NOT NULL CHECK (source ~ '^[a-z][a-z-]{0,39}$'),
            subject text NOT NULL CHECK (subject ~ %2$L),
            sequence bigint NOT NULL CHECK (sequence >= 1),
            event_id uuid NOT NULL,
            cause_id uuid NOT NULL,
            PRIMARY KEY (source, subject)
        );
        COMMENT ON TABLE %1$I.kit_inbox IS
            'Last event of each subject of other modules that this module has handled.';
        SELECT kit.keep('%1$I.kit_inbox', 'state');
        CREATE TRIGGER kit_guard BEFORE UPDATE ON %1$I.kit_inbox
            FOR EACH ROW EXECUTE FUNCTION kit.guard_inbox();
        ALTER TABLE %1$I.kit_inbox ENABLE ALWAYS TRIGGER kit_guard;
    $sql$, module, subject_form);
END;
$$;

SELECT kit.equip_events(name) FROM kit.modules;
