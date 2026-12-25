-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- One row for each key of a caller and a changing operation: a keyed mark of the content,
-- never the content, and the first answer where one is kept (IDs, codes and times only).
CREATE TABLE connector.request (
    caller text NOT NULL CHECK (length(caller) <= 200),
    operation text NOT NULL CHECK (length(operation) <= 100),
    key uuid NOT NULL,
    content text NOT NULL CHECK (length(content) = 64),
    answer text CHECK (length(answer) <= 65536),
    finished boolean NOT NULL,
    held_until timestamptz,
    cause_id uuid NOT NULL,
    PRIMARY KEY (caller, operation, key)
);
SELECT kit.keep('connector.request', 'state');

-- Nobody else uses the key until the end of the transaction. With a time to hold, the key of
-- an operation with steps outside stays taken after it. Answers NEW, SAME with the first
-- answer, RUNNING or KEY_REUSED.
CREATE FUNCTION connector.take_key(
    p_caller text, p_operation text, p_key uuid, p_content text, p_hold_ms bigint,
    OUT outcome text, OUT first_answer text
) LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    found connector.request;
BEGIN
    PERFORM pg_advisory_xact_lock(7382, hashtext(p_caller || ' ' || p_operation || ' ' || p_key));
    SELECT r.* INTO found FROM connector.request AS r
    WHERE r.caller = p_caller AND r.operation = p_operation AND r.key = p_key;
    outcome := CASE
        WHEN found.key IS NULL THEN 'NEW'
        WHEN found.content <> p_content THEN 'KEY_REUSED'
        WHEN found.finished THEN 'SAME'
        WHEN found.held_until > clock_timestamp() THEN 'RUNNING'
        ELSE 'NEW' END;
    first_answer := CASE outcome WHEN 'SAME' THEN found.answer END;
    IF outcome = 'NEW' AND p_hold_ms IS NOT NULL THEN
        INSERT INTO connector.request AS r
            (caller, operation, key, content, finished, held_until)
        VALUES (p_caller, p_operation, p_key, p_content, false,
            clock_timestamp() + p_hold_ms * interval '1 millisecond')
        ON CONFLICT (caller, operation, key) DO UPDATE SET held_until = excluded.held_until
            WHERE NOT r.finished;
    END IF;
END $$;

-- The first answer. A finished row is never changed.
CREATE FUNCTION connector.keep_answer(
    p_caller text, p_operation text, p_key uuid, p_content text, p_answer text
) RETURNS text
LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    INSERT INTO connector.request AS r (caller, operation, key, content, answer, finished)
    VALUES (p_caller, p_operation, p_key, p_content, p_answer, true)
    ON CONFLICT (caller, operation, key) DO UPDATE
        SET answer = excluded.answer, finished = true, held_until = NULL
        WHERE NOT r.finished AND r.content = excluded.content;
    SELECT 'DONE';
$$;

-- The work ended without a result, so the same request may be made again.
CREATE FUNCTION connector.release_key(p_caller text, p_operation text, p_key uuid)
RETURNS text
LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    UPDATE connector.request AS r SET held_until = '-infinity'
    WHERE r.caller = p_caller AND r.operation = p_operation AND r.key = p_key
        AND NOT r.finished;
    SELECT 'DONE';
$$;

REVOKE INSERT, UPDATE, DELETE ON connector.request FROM connector_write;
GRANT EXECUTE ON FUNCTION connector.take_key(text, text, uuid, text, bigint),
    connector.keep_answer(text, text, uuid, text, text),
    connector.release_key(text, text, uuid) TO connector_write;

-- The trace of the movement stands on the call and on each of its attempts (CNX-080): that of
-- the request that stored the call, also for what a job sends later.
ALTER TABLE connector.call ADD COLUMN trace bytea CHECK (octet_length(trace) = 16);
ALTER TABLE connector.attempt ADD COLUMN trace bytea CHECK (octet_length(trace) = 16);

CREATE FUNCTION connector.traced() RETURNS trigger
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF TG_TABLE_NAME = 'attempt' THEN
        SELECT c.trace INTO NEW.trace FROM connector.call AS c WHERE c.id = NEW.call_id;
    ELSE
        NEW.trace := NULL;
    END IF;
    IF NEW.trace IS NULL THEN
        SELECT k.trace INTO NEW.trace FROM kit.causes AS k WHERE k.id = kit.current_cause();
    END IF;
    RETURN NEW;
END $$;
CREATE TRIGGER traced BEFORE INSERT ON connector.call
    FOR EACH ROW EXECUTE FUNCTION connector.traced();
CREATE TRIGGER traced BEFORE INSERT ON connector.attempt
    FOR EACH ROW EXECUTE FUNCTION connector.traced();

-- An item about an unknown code closes by itself when its translation arrives. Nobody
-- decided it; every other decision still names who took it.
ALTER TABLE connector.open_item
    DROP CONSTRAINT open_item_check,
    ADD CONSTRAINT open_item_check CHECK (
        (state = 'decided') = (decision IS NOT NULL AND decided_at IS NOT NULL)
        AND (state = 'decided' OR decided_by IS NULL)
        AND (state <> 'decided' OR decided_by IS NOT NULL
            OR (kind = 'code_unmapped' AND reason_code IS NOT DISTINCT FROM 'translated')));
CREATE FUNCTION connector.close_translated() RETURNS trigger
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    UPDATE connector.open_item AS i SET state = 'decided', decision = 'dismiss',
        reason_code = 'translated', decided_at = transaction_timestamp()
    WHERE i.connector_id = NEW.connector_id AND i.kind = 'code_unmapped' AND i.state = 'open'
        AND EXISTS (SELECT 1 FROM jsonb_array_elements(NEW.rules -> 'translations') AS t
            WHERE t ->> 'code' = i.subject_ref);
    RETURN NULL;
END $$;
CREATE TRIGGER close_translated AFTER INSERT OR UPDATE ON connector.registration
    FOR EACH ROW EXECUTE FUNCTION connector.close_translated();
