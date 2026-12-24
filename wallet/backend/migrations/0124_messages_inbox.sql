-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- The inbox, documents and secure letters, and the removal of content. A row of a message
-- stays as proof of what was sent; removal takes its values and hides it.

CREATE INDEX message_inbox ON message.message (party_id, id DESC) WHERE removed_at IS NULL;
CREATE INDEX message_unread ON message.message (party_id)
    WHERE removed_at IS NULL AND read_at IS NULL;
CREATE INDEX message_age ON message.message (created_at) WHERE removed_at IS NULL;
CREATE INDEX message_status ON message.message (party_id, id DESC);

CREATE TABLE message.document (
    message_id uuid NOT NULL REFERENCES message.message (id),
    number int NOT NULL CHECK (number > 0),
    reference text NOT NULL,
    hash bytea NOT NULL CHECK (octet_length(hash) = 32),
    valid_from timestamptz NOT NULL,
    valid_until timestamptz,
    opened_at timestamptz,
    confirmed_at timestamptz,
    device_id uuid,
    cause_id uuid NOT NULL,
    PRIMARY KEY (message_id, number),
    UNIQUE (message_id, reference)
);
SELECT kit.keep('message.document', 'state');

-- The proof of reading is written once and the file it is about never changes.
CREATE FUNCTION message.guard_document() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF (NEW.message_id, NEW.number, NEW.reference, NEW.hash, NEW.valid_from, NEW.valid_until)
        IS DISTINCT FROM
        (OLD.message_id, OLD.number, OLD.reference, OLD.hash, OLD.valid_from, OLD.valid_until)
        OR (OLD.opened_at IS NOT NULL AND NEW.opened_at IS DISTINCT FROM OLD.opened_at)
        OR (OLD.confirmed_at IS NOT NULL
            AND (NEW.confirmed_at, NEW.device_id) IS DISTINCT FROM
                (OLD.confirmed_at, OLD.device_id)) THEN
        RAISE EXCEPTION 'change of a document not drawn' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END $$;
CREATE TRIGGER guard BEFORE UPDATE ON message.document
    FOR EACH ROW EXECUTE FUNCTION message.guard_document();

-- Marks own messages as read and returns those read for the first time. Nothing is changed
-- and NULL returned if one of them is not a message of this person.
CREATE FUNCTION message.mark_read(p_party uuid, p_ids uuid[], p_device uuid) RETURNS uuid[]
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    v_found int;
    v_new uuid[];
BEGIN
    PERFORM FROM message.message m WHERE m.id = ANY(p_ids) ORDER BY m.id FOR UPDATE;
    SELECT count(*) INTO v_found FROM message.message m
    WHERE m.id = ANY(p_ids) AND m.party_id = p_party AND m.removed_at IS NULL;
    IF v_found <> (SELECT count(DISTINCT i) FROM unnest(p_ids) AS i) THEN
        RETURN NULL;
    END IF;
    SELECT COALESCE(array_agg(m.id), '{}') INTO v_new FROM message.message m
    WHERE m.id = ANY(p_ids) AND m.read_at IS NULL;
    UPDATE message.message m SET read_at = transaction_timestamp(),
        state = CASE WHEN m.state IN ('sent', 'delivered', 'failed', 'expired') THEN 'read'
            ELSE m.state END
    WHERE m.id = ANY(v_new);
    UPDATE message.document d SET opened_at = transaction_timestamp(), device_id = p_device
    WHERE d.message_id = ANY(p_ids) AND d.opened_at IS NULL;
    RETURN v_new;
END $$;

-- Confirms the reading of a letter of one's own, once.
CREATE FUNCTION message.confirm_read(p_party uuid, p_id uuid, p_device uuid) RETURNS boolean
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF message.mark_read(p_party, ARRAY[p_id], p_device) IS NULL THEN
        RETURN false;
    END IF;
    UPDATE message.document d SET confirmed_at = transaction_timestamp(), device_id = p_device
    WHERE d.message_id = p_id AND d.confirmed_at IS NULL;
    RETURN EXISTS (SELECT FROM message.document d WHERE d.message_id = p_id);
END $$;

-- After the erasure of a party: values, addresses and hashes of addresses go.
CREATE FUNCTION message.erase(p_party uuid) RETURNS int
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    v_count int;
BEGIN
    UPDATE message.delivery d SET state = 'skipped', reason = 'party_erased'
    FROM message.message m
    WHERE m.id = d.message_id AND m.party_id = p_party AND d.state = 'queued';
    UPDATE message.message m SET sealed = '', removed_at = transaction_timestamp()
    WHERE m.party_id = p_party AND m.removed_at IS NULL;
    GET DIAGNOSTICS v_count = ROW_COUNT;
    DELETE FROM message.push_address a WHERE a.party_id = p_party;
    DELETE FROM message.email_state e WHERE e.party_id = p_party;
    RETURN v_count;
END $$;

REVOKE ALL ON FUNCTION message.mark_read(uuid, uuid[], uuid),
    message.confirm_read(uuid, uuid, uuid), message.erase(uuid) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION message.mark_read(uuid, uuid[], uuid),
    message.confirm_read(uuid, uuid, uuid), message.erase(uuid) TO message_write;
