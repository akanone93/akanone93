-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- Callbacks (connectors.md §2.5, §3.5) and items that need a decision (§17). A callback is
-- kept once per message, its changes of state are those of §3.5, one of a subject is handed
-- over at a time, and its sealed content is gone when it is final (CNX-042 to CNX-046, CNX-085).

ALTER TABLE connector.registration ADD COLUMN callback_path text NOT NULL UNIQUE
    CHECK (callback_path ~ '^[a-z2-7]{26}$');

CREATE INDEX call_reference ON connector.call (connector_id, external_ref)
    WHERE external_ref IS NOT NULL;

CREATE TABLE connector.inbound (
    cause_id uuid NOT NULL,
    id uuid PRIMARY KEY,
    connector_id text NOT NULL REFERENCES connector.registration,
    name text NOT NULL,
    callback_ref text NOT NULL CHECK (length(callback_ref) <= 64),
    message_key text NOT NULL CHECK (length(message_key) BETWEEN 1 AND 200),
    raw_hash text NOT NULL CHECK (length(raw_hash) = 64),
    owner text NOT NULL,
    result boolean NOT NULL,
    request_key text,
    external_ref text CHECK (length(external_ref) <= 64),
    subject_key text NOT NULL,
    position bigint NOT NULL,
    received_at timestamptz NOT NULL,
    occurred_at timestamptz,
    answer_by timestamptz,
    handled_at timestamptz,
    sealed text[],
    state text NOT NULL DEFAULT 'stored'
        CHECK (state IN ('stored', 'waiting', 'handled', 'unmatched', 'dismissed')),
    effect boolean NOT NULL DEFAULT true,
    call_id uuid REFERENCES connector.call,
    answer bytea,
    repeats integer NOT NULL DEFAULT 0,
    claimed_until timestamptz,
    next_attempt_at timestamptz NOT NULL,
    UNIQUE (connector_id, message_key, callback_ref),
    CHECK (state NOT IN ('handled', 'dismissed') OR (sealed IS NULL AND claimed_until IS NULL)),
    CHECK ((state = 'handled') = (handled_at IS NOT NULL))
);
CREATE UNIQUE INDEX inbound_claimed ON connector.inbound (connector_id, subject_key)
    WHERE claimed_until IS NOT NULL;
CREATE INDEX inbound_subject ON connector.inbound (connector_id, subject_key, position);
CREATE INDEX inbound_due ON connector.inbound (next_attempt_at)
    WHERE state IN ('stored', 'waiting') OR (state = 'unmatched' AND call_id IS NOT NULL);

CREATE FUNCTION connector.guard_inbound() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF TG_OP = 'INSERT' THEN
        IF NEW.state <> 'stored' THEN
            RAISE EXCEPTION 'a callback begins stored' USING ERRCODE = 'WC003';
        END IF;
    ELSIF (NEW.id, NEW.connector_id, NEW.name, NEW.message_key, NEW.raw_hash, NEW.callback_ref)
        IS DISTINCT FROM
        (OLD.id, OLD.connector_id, OLD.name, OLD.message_key, OLD.raw_hash, OLD.callback_ref)
        OR (NEW.state <> OLD.state AND (OLD.state, NEW.state) NOT IN (('stored', 'handled'),
            ('stored', 'waiting'), ('waiting', 'handled'), ('waiting', 'unmatched'),
            ('unmatched', 'handled'), ('unmatched', 'dismissed'))) THEN
        RAISE EXCEPTION 'this change of a callback is not drawn' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard BEFORE INSERT OR UPDATE ON connector.inbound
    FOR EACH ROW EXECUTE FUNCTION connector.guard_inbound();
SELECT kit.keep('connector.inbound', 'state');

-- Takes a callback for one hand-over, or says why it is not handed over now.
CREATE FUNCTION connector.claim(p_id uuid, p_now timestamptz, p_until timestamptz) RETURNS text
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE c connector.inbound;
BEGIN
    SELECT * INTO c FROM connector.inbound WHERE id = p_id;
    PERFORM pg_advisory_xact_lock(7361, hashtext(c.connector_id || ' ' || c.subject_key));
    SELECT * INTO c FROM connector.inbound WHERE id = p_id FOR UPDATE;
    IF c.id IS NULL OR c.state IN ('handled', 'dismissed')
        OR (c.state = 'unmatched' AND c.call_id IS NULL) THEN
        RETURN 'gone';
    END IF;
    UPDATE connector.inbound SET claimed_until = NULL
        WHERE connector_id = c.connector_id AND subject_key = c.subject_key
            AND claimed_until <= p_now;
    IF EXISTS (SELECT 1 FROM connector.inbound WHERE connector_id = c.connector_id
            AND subject_key = c.subject_key AND claimed_until IS NOT NULL) THEN
        RETURN 'busy';
    END IF;
    IF EXISTS (SELECT 1 FROM connector.inbound AS e WHERE e.connector_id = c.connector_id
            AND e.subject_key = c.subject_key AND e.state IN ('stored', 'waiting')
            AND (e.position, e.received_at, e.id) < (c.position, c.received_at, c.id)) THEN
        IF c.state = 'stored' THEN
            UPDATE connector.inbound SET state = 'waiting' WHERE id = p_id;
        END IF;
        RETURN 'busy';
    END IF;
    IF EXISTS (SELECT 1 FROM connector.inbound AS l WHERE l.connector_id = c.connector_id
            AND l.subject_key = c.subject_key AND l.state = 'handled' AND l.effect
            AND l.position > c.position) THEN
        UPDATE connector.inbound SET state = 'handled', effect = false, handled_at = p_now,
            sealed = NULL WHERE id = p_id;
        RETURN 'older';
    END IF;
    IF c.result AND c.call_id IS NULL THEN
        SELECT k.id INTO c.call_id FROM connector.call AS k
            WHERE k.connector_id = c.connector_id AND k.request_key::text = c.request_key;
        IF c.call_id IS NULL THEN
            SELECT k.id INTO c.call_id FROM connector.call AS k
                WHERE k.connector_id = c.connector_id AND k.external_ref = c.external_ref
                LIMIT 1;
        END IF;
        IF c.call_id IS NULL THEN
            IF c.state = 'stored' THEN
                UPDATE connector.inbound SET state = 'waiting' WHERE id = p_id;
            END IF;
            RETURN 'unmatched';
        END IF;
        UPDATE connector.inbound SET call_id = c.call_id WHERE id = p_id;
    END IF;
    IF EXISTS (SELECT 1 FROM connector.health AS h WHERE h.connector_id = c.connector_id
            AND h.hold_callbacks)
        OR EXISTS (SELECT 1 FROM connector.stop AS s WHERE s.scope IN ('cell', 'part:connector',
            'connector:' || c.connector_id)
            AND (s.until IS NULL OR s.until > transaction_timestamp())) THEN
        IF c.state = 'stored' THEN
            UPDATE connector.inbound SET state = 'waiting' WHERE id = p_id;
        END IF;
        RETURN 'held';
    END IF;
    UPDATE connector.inbound SET claimed_until = p_until WHERE id = p_id;
    RETURN 'claimed';
END;
$$;
GRANT EXECUTE ON FUNCTION connector.claim(uuid, timestamptz, timestamptz) TO connector_write;

-- Refused messages: time, sender address and reason, nothing of the content (CNX-041).
CREATE TABLE connector.refusal (
    cause_id uuid NOT NULL,
    connector_id text NOT NULL REFERENCES connector.registration,
    at timestamptz NOT NULL,
    sender_address text NOT NULL CHECK (length(sender_address) <= 64),
    reason text NOT NULL CHECK (reason IN ('too_large', 'address', 'certificate', 'signature',
        'time', 'limits', 'unread')),
    told boolean NOT NULL
);
CREATE INDEX refusal_sender ON connector.refusal (connector_id, sender_address, at);
CREATE INDEX refusal_reason ON connector.refusal (connector_id, reason, at);
SELECT kit.keep('connector.refusal', 'history');

CREATE TABLE connector.block (
    cause_id uuid NOT NULL,
    connector_id text NOT NULL REFERENCES connector.registration,
    sender_address text NOT NULL,
    until timestamptz NOT NULL,
    PRIMARY KEY (connector_id, sender_address)
);
SELECT kit.keep('connector.block', 'state');

-- Records one refusal, blocks a sender at the limit for ten minutes and returns, at most once a
-- minute for a connector and reason, how many there have been since it was last told.
CREATE FUNCTION connector.refuse(p_connector text, p_sender text, p_reason text,
    p_now timestamptz, p_limit integer) RETURNS integer
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE v_told timestamptz; v_number integer := 0;
BEGIN
    PERFORM pg_advisory_xact_lock(7362, hashtext(p_connector || ' ' || p_reason));
    -- Refused unread: one row a minute is enough, so that a flood fills nothing.
    IF p_reason = 'unread' AND EXISTS (SELECT 1 FROM connector.refusal
            WHERE connector_id = p_connector AND sender_address = p_sender AND reason = 'unread'
                AND at > p_now - interval '1 minute') THEN
        RETURN 0;
    END IF;
    SELECT max(at) INTO v_told FROM connector.refusal
        WHERE connector_id = p_connector AND reason = p_reason AND told;
    IF v_told IS NULL OR v_told <= p_now - interval '1 minute' THEN
        SELECT count(*)::integer + 1 INTO v_number FROM connector.refusal
            WHERE connector_id = p_connector AND reason = p_reason
                AND at > coalesce(v_told, '-infinity');
    END IF;
    INSERT INTO connector.refusal (connector_id, at, sender_address, reason, told)
        VALUES (p_connector, p_now, p_sender, p_reason, v_number > 0);
    IF p_reason <> 'unread' AND (SELECT count(*) >= p_limit FROM connector.refusal
            WHERE connector_id = p_connector AND sender_address = p_sender AND reason <> 'unread'
                AND at > p_now - interval '1 minute') THEN
        INSERT INTO connector.block (connector_id, sender_address, until)
            VALUES (p_connector, p_sender, p_now + interval '10 minutes')
            ON CONFLICT (connector_id, sender_address) DO UPDATE SET until = EXCLUDED.until;
    END IF;
    RETURN v_number;
END;
$$;
GRANT EXECUTE ON FUNCTION connector.refuse(text, text, text, timestamptz, integer)
    TO connector_write;

-- Items: one of a kind for each subject, decided once.
ALTER TABLE connector.open_item
    DROP CONSTRAINT open_item_subject_ref_fkey,
    DROP CONSTRAINT open_item_kind_check,
    DROP CONSTRAINT open_item_subject_ref_kind_key,
    ALTER COLUMN subject_ref TYPE text,
    ADD COLUMN opened_at timestamptz NOT NULL DEFAULT transaction_timestamp(),
    ADD COLUMN decision text,
    ADD COLUMN reason_code text,
    ADD COLUMN decided_by text,
    ADD COLUMN decided_at timestamptz,
    ADD COLUMN wait_until timestamptz,
    ADD UNIQUE (connector_id, subject_ref, kind),
    ADD CHECK (kind IN ('reference_unknown', 'message_unreadable', 'contradiction',
        'outcome_unknown', 'file_missing', 'file_gap', 'file_refused', 'file_changed',
        'code_unmapped')),
    ADD CHECK ((state = 'decided') = (decision IS NOT NULL AND decided_by IS NOT NULL
        AND decided_at IS NOT NULL)),
    -- The decisions that §17 gives each kind.
    ADD CHECK (decision IS NULL OR (kind, decision) IN (('reference_unknown', 'match'),
        ('reference_unknown', 'dismiss'), ('message_unreadable', 'repeat'),
        ('message_unreadable', 'dismiss'), ('contradiction', 'keep'),
        ('contradiction', 'inform_owner'), ('outcome_unknown', 'done'),
        ('outcome_unknown', 'refused'), ('outcome_unknown', 'given_up'),
        ('file_missing', 'wait'), ('file_missing', 'skip'), ('file_gap', 'wait'),
        ('file_gap', 'skip'), ('file_refused', 'ask_again'), ('file_refused', 'dismiss'),
        ('file_changed', 'accept'), ('file_changed', 'dismiss'), ('code_unmapped', 'dismiss')));
CREATE INDEX open_item_listed ON connector.open_item (state, connector_id, id);

CREATE FUNCTION connector.guard_item() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF OLD.state = 'decided' THEN
        RAISE EXCEPTION 'an item is decided once' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard BEFORE UPDATE ON connector.open_item
    FOR EACH ROW EXECUTE FUNCTION connector.guard_item();

CREATE FUNCTION connector.item_json(p_id uuid) RETURNS text
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT jsonb_strip_nulls(jsonb_build_object('id', i.id, 'connectorId', i.connector_id,
        'kind', 'CONNECTOR_ITEM_KIND_' || upper(i.kind), 'subjectRef', i.subject_ref,
        'state', 'CONNECTOR_ITEM_STATE_' || upper(i.state),
        'openedAt', connector.instant(i.opened_at),
        'decision', 'CONNECTOR_DECISION_' || upper(i.decision), 'reasonCode', i.reason_code,
        'decidedBy', i.decided_by, 'decidedAt', connector.instant(i.decided_at)))::text
    FROM connector.open_item AS i WHERE i.id = p_id;
$$;
GRANT EXECUTE ON FUNCTION connector.item_json(uuid) TO connector_write, connector_read;
