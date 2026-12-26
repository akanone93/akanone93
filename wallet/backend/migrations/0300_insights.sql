-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
-- Consent and privacy (INS-001 to INS-007). The database holds what makes a deletion final:
-- every result carries the number of the consent under which it was made, the number rises with
-- each end of a consent, and a result of another number or of a person without consent is
-- refused. The status of a person changes only through the functions below.

SELECT kit.add_module('insight');
SELECT kit.add_part('insight', '{insight}', '{}');

CREATE TABLE insight.status (
    party_id text PRIMARY KEY CHECK (party_id ~ '^pty_[0-9a-z]{26}$'),
    state text NOT NULL CHECK (state IN ('off', 'building', 'ready', 'erasing')),
    consent_no bigint NOT NULL CHECK (consent_no >= 0),
    consent_record_id text CHECK (consent_record_id ~ '^cns_[0-9a-z]{26}$'),
    cursor text CHECK (length(cursor) BETWEEN 1 AND 200),
    synced_to timestamptz,
    erase_due_at timestamptz,
    cause_id uuid NOT NULL,
    CHECK ((state = 'erasing') = (erase_due_at IS NOT NULL)),
    CHECK (state NOT IN ('building', 'ready') OR consent_record_id IS NOT NULL),
    CHECK (state IN ('building', 'ready') OR (cursor IS NULL AND synced_to IS NULL))
);
CREATE INDEX status_open ON insight.status (party_id) WHERE state <> 'off';
SELECT kit.keep('insight.status', 'state');

CREATE FUNCTION insight.guard_status() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF TG_OP = 'INSERT' THEN
        IF NEW.state NOT IN ('off', 'building', 'erasing') THEN
            RAISE EXCEPTION 'an analysis does not begin ready' USING ERRCODE = 'WC003';
        END IF;
    ELSIF NEW.party_id <> OLD.party_id
        OR (NEW.state <> OLD.state AND (OLD.state, NEW.state) NOT IN (('off', 'building'),
            ('building', 'ready'), ('ready', 'building'), ('building', 'erasing'),
            ('ready', 'erasing'), ('erasing', 'off'))) THEN
        RAISE EXCEPTION 'this change of an analysis is not drawn' USING ERRCODE = 'WC003';
    ELSIF NEW.consent_no <> OLD.consent_no
        + (CASE WHEN NEW.state = 'erasing' AND OLD.state <> 'erasing' THEN 1 ELSE 0 END) THEN
        RAISE EXCEPTION 'the number of the consent rises with each end and only then'
            USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard BEFORE INSERT OR UPDATE ON insight.status
    FOR EACH ROW EXECUTE FUNCTION insight.guard_status();
ALTER TABLE insight.status ENABLE ALWAYS TRIGGER guard;

-- Consent records that have ended. An answer that is older than the end cannot begin again.
CREATE TABLE insight.ended (
    record_id text PRIMARY KEY CHECK (record_id ~ '^cns_[0-9a-z]{26}$'),
    party_id text NOT NULL CHECK (party_id ~ '^pty_[0-9a-z]{26}$'),
    ended_at timestamptz NOT NULL,
    cause_id uuid NOT NULL
);
SELECT kit.keep('insight.ended', 'history');

-- The guard of every table with results of a person. It locks the status of the person, so
-- that one person's results are written one after the other and an end of the consent waits
-- for them, and refuses a row of an ended or missing consent.
CREATE FUNCTION insight.guard_consent() RETURNS trigger
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    found insight.status;
BEGIN
    SELECT s.* INTO found FROM insight.status AS s
    WHERE s.party_id = NEW.party_id FOR NO KEY UPDATE;
    IF found.party_id IS NULL OR found.state NOT IN ('building', 'ready')
        OR found.consent_no <> NEW.consent_no
        OR (TG_OP = 'UPDATE' AND NEW.party_id <> OLD.party_id) THEN
        RAISE EXCEPTION 'no consent holds for these results' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;

-- Takes the status until the end of the transaction. False where the consent of this number
-- no longer holds.
CREATE FUNCTION insight.hold(p_party text, p_no bigint) RETURNS boolean
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    PERFORM 1 FROM insight.status AS s
    WHERE s.party_id = p_party AND s.consent_no = p_no
        AND s.state IN ('building', 'ready') FOR NO KEY UPDATE;
    RETURN FOUND;
END;
$$;

-- Opens the analysis under a consent record. Answers OPEN, the number, or ENDED for a record
-- that has ended, ERASING while results are deleted, OTHER where another record is open.
CREATE FUNCTION insight.begin_analysis(
    p_party text, p_record text, OUT outcome text, OUT number bigint
) LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    found insight.status;
BEGIN
    PERFORM pg_advisory_xact_lock(7300, hashtext(p_party));
    SELECT s.* INTO found FROM insight.status AS s
    WHERE s.party_id = p_party FOR NO KEY UPDATE;
    number := coalesce(found.consent_no, 0);
    IF EXISTS (SELECT 1 FROM insight.ended AS e WHERE e.record_id = p_record) THEN
        outcome := 'ENDED';
    ELSIF found.party_id IS NULL THEN
        INSERT INTO insight.status (party_id, state, consent_no, consent_record_id)
        VALUES (p_party, 'building', 0, p_record);
        outcome := 'OPEN';
    ELSIF found.state = 'off' THEN
        UPDATE insight.status SET state = 'building', consent_record_id = p_record
        WHERE party_id = p_party;
        outcome := 'OPEN';
    ELSIF found.state = 'erasing' THEN
        outcome := 'ERASING';
    ELSIF found.consent_record_id = p_record THEN
        outcome := 'OPEN';
    ELSE
        outcome := 'OTHER';
    END IF;
END;
$$;

-- A consent ends. p_record null: whatever record is open, as for a closed party. The record is
-- remembered; the analysis of another record stays. True where a deletion is now due.
CREATE FUNCTION insight.end_analysis(p_party text, p_record text, p_within_seconds integer)
RETURNS boolean
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    found insight.status;
    record text;
BEGIN
    IF p_within_seconds NOT BETWEEN 1 AND 86400 THEN
        RAISE EXCEPTION 'a deletion is due within a day' USING ERRCODE = 'WC003';
    END IF;
    PERFORM pg_advisory_xact_lock(7300, hashtext(p_party));
    SELECT s.* INTO found FROM insight.status AS s
    WHERE s.party_id = p_party FOR NO KEY UPDATE;
    record := coalesce(p_record, found.consent_record_id);
    IF record IS NOT NULL THEN
        INSERT INTO insight.ended (record_id, party_id, ended_at)
        VALUES (record, p_party, transaction_timestamp())
        ON CONFLICT (record_id) DO NOTHING;
    END IF;
    IF found.party_id IS NULL OR found.state NOT IN ('building', 'ready')
        OR (p_record IS NOT NULL AND found.consent_record_id <> p_record) THEN
        RETURN coalesce(found.state = 'erasing', false);
    END IF;
    UPDATE insight.status SET state = 'erasing', consent_no = consent_no + 1,
        cursor = NULL, synced_to = NULL,
        erase_due_at = transaction_timestamp() + make_interval(secs => p_within_seconds)
    WHERE party_id = p_party;
    RETURN true;
END;
$$;

-- The first answer of every key: the request as its hash. Answers name budgets and amounts of
-- a person, so they are results and are deleted with them.
CREATE TABLE insight.request (
    caller text NOT NULL CHECK (length(caller) BETWEEN 1 AND 200),
    operation text NOT NULL CHECK (operation ~ '^[A-Za-z]{1,40}$'),
    key text NOT NULL CHECK (key ~ '^[0-9a-f-]{36}$'),
    content text NOT NULL CHECK (content ~ '^[0-9a-f]{64}$'),
    answer text NOT NULL CHECK (answer ~ '^[A-Za-z0-9_.:/+{}\[\]",=~-]+$'),
    party_id text NOT NULL,
    consent_no bigint NOT NULL,
    cause_id uuid NOT NULL,
    PRIMARY KEY (caller, operation, key)
);
CREATE INDEX request_party ON insight.request (party_id);
SELECT kit.keep('insight.request', 'passing');
CREATE TRIGGER a_consent BEFORE INSERT OR UPDATE ON insight.request
    FOR EACH ROW EXECUTE FUNCTION insight.guard_consent();
ALTER TABLE insight.request ENABLE ALWAYS TRIGGER a_consent;

CREATE FUNCTION insight.take_key(
    p_caller text, p_operation text, p_key text, p_content text,
    OUT outcome text, OUT first_answer text
) LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    found insight.request;
BEGIN
    PERFORM pg_advisory_xact_lock(7301, hashtext(p_caller || ' ' || p_operation || ' ' || p_key));
    SELECT r.* INTO found FROM insight.request AS r
    WHERE r.caller = p_caller AND r.operation = p_operation AND r.key = p_key;
    outcome := CASE WHEN found.key IS NULL THEN 'NEW'
        WHEN found.content = p_content THEN 'SAME' ELSE 'KEY_REUSED' END;
    first_answer := CASE outcome WHEN 'SAME' THEN found.answer END;
END;
$$;

-- Deletes every result of a person whose consent has ended. False where none is due. Each
-- later migration that adds a table of results replaces this function.
CREATE FUNCTION insight.erase(p_party text) RETURNS boolean
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    PERFORM 1 FROM insight.status AS s
    WHERE s.party_id = p_party AND s.state = 'erasing' FOR NO KEY UPDATE;
    IF NOT FOUND THEN
        RETURN false;
    END IF;
    DELETE FROM insight.request WHERE party_id = p_party;
    UPDATE insight.status SET state = 'off', erase_due_at = NULL, consent_record_id = NULL
    WHERE party_id = p_party;
    RETURN true;
END;
$$;

-- The role reads the status and changes it only through the functions above.
REVOKE INSERT, UPDATE ON insight.status, insight.ended FROM insight_write;
REVOKE UPDATE, DELETE ON insight.request FROM insight_write;
GRANT EXECUTE ON FUNCTION insight.hold(text, bigint),
    insight.begin_analysis(text, text),
    insight.end_analysis(text, text, integer),
    insight.take_key(text, text, text, text),
    insight.erase(text)
    TO insight_write;
