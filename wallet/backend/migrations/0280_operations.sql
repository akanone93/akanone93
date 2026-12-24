-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- Schema and roles. Each table that follows is registered with kit.keep, which
-- gives the rights of the roles; rules that protect money are constraints here.

SELECT kit.add_module('operations');
SELECT kit.add_part('operations', '{operations}', '{}');

-- Declared links of staff to parties: their own, a relative's (OPS-017). Only added.
CREATE TABLE operations.staff_link (
    id uuid PRIMARY KEY,
    person_id text NOT NULL,
    party_id text NOT NULL,
    kind text NOT NULL CHECK (kind IN ('own', 'relative')),
    unit text NOT NULL CHECK (unit <> ''),
    from_at timestamptz NOT NULL,
    until_at timestamptz CHECK (until_at > from_at),
    cause_id uuid NOT NULL
);
CREATE INDEX staff_link_party ON operations.staff_link (party_id);
SELECT kit.keep('operations.staff_link', 'history');

-- One row for each search, never the value searched for (OPS-012).
CREATE TABLE operations.search (
    id uuid PRIMARY KEY,
    person_id text NOT NULL,
    kind text NOT NULL CHECK (kind IN ('phone', 'identity_number', 'wallet_number',
        'card_last_four', 'movement_reference', 'party_id')),
    daily_max integer NOT NULL CHECK (daily_max BETWEEN 20 AND 2000),
    at timestamptz NOT NULL,
    cause_id uuid NOT NULL
);
CREATE INDEX search_person_at ON operations.search (person_id, at);
SELECT kit.keep('operations.search', 'history');

-- The result of a search: how many entries, or the code of the refusal.
CREATE TABLE operations.search_result (
    search_id uuid PRIMARY KEY REFERENCES operations.search (id),
    results integer NOT NULL CHECK (results BETWEEN 0 AND 20),
    refusal text CHECK (refusal IN ('WLT-2507', 'WLT-2508')),
    cause_id uuid NOT NULL
);
SELECT kit.keep('operations.search_result', 'history');

-- Skips the row when the person has used up the day, whoever asks. The lock makes
-- searches of one person count one after the other; the time is the database's own.
CREATE FUNCTION operations.guard_search() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    PERFORM pg_advisory_xact_lock(7380, hashtext(NEW.person_id));
    NEW.at := transaction_timestamp();
    IF (SELECT count(*) FROM operations.search AS s
        WHERE s.person_id = NEW.person_id
          AND s.at >= date_trunc('day', NEW.at, 'UTC')) >= NEW.daily_max THEN
        RETURN NULL;
    END IF;
    RETURN NEW;
END $$;
CREATE TRIGGER guard_search BEFORE INSERT ON operations.search
    FOR EACH ROW EXECUTE FUNCTION operations.guard_search();

-- The items of the queues (OPS-040 to 043). One row for each ID; a repeat updates it.
CREATE TABLE operations.item (
    id text PRIMARY KEY,
    kind text NOT NULL CHECK (kind IN ('identity_review', 'recovery_review', 'held_movements',
        'wallet_review', 'aml_alerts', 'screening_hits', 'unknown_movements', 'reconciliation',
        'complaints', 'disputes', 'loan_review', 'hardship', 'agent_review', 'merchant_review',
        'partner_review', 'privacy_requests', 'fraud_reports', 'migration_exceptions')),
    subject_id text NOT NULL,
    party_id text,
    priority smallint NOT NULL CHECK (priority BETWEEN 0 AND 3),
    reason_code text NOT NULL,
    deadline_at timestamptz NOT NULL,
    created_at timestamptz NOT NULL DEFAULT transaction_timestamp(),
    state text NOT NULL DEFAULT 'new' CHECK (state IN
        ('new', 'claimed', 'waiting', 'proposed', 'decided', 'returned', 'escalated')),
    claimed_by text,
    claimed_at timestamptz,
    last_activity_at timestamptz,
    etag bigint NOT NULL DEFAULT 1,
    cause_id uuid NOT NULL,
    CHECK ((claimed_by IS NOT NULL) = (state IN ('claimed', 'waiting', 'proposed'))),
    CHECK ((claimed_by IS NULL) = (claimed_at IS NULL)
        AND (claimed_by IS NULL) = (last_activity_at IS NULL))
);
CREATE INDEX item_open ON operations.item (priority, deadline_at, id)
    WHERE state IN ('new', 'returned', 'escalated');
CREATE INDEX item_idle ON operations.item (last_activity_at) WHERE state = 'claimed';
SELECT kit.keep('operations.item', 'state');

-- Only the changes of the state machine; a claim is never moved from one person to
-- another, whoever asks, and a decided item stays as it is.
CREATE FUNCTION operations.guard_item() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF TG_OP = 'INSERT' THEN
        IF NEW.state <> 'new' THEN
            RAISE EXCEPTION 'an item begins new' USING ERRCODE = 'WC003';
        END IF;
        RETURN NEW;
    END IF;
    IF OLD.state = 'decided'
        OR NEW.id <> OLD.id OR NEW.kind <> OLD.kind OR NEW.subject_id <> OLD.subject_id
        OR NEW.party_id IS DISTINCT FROM OLD.party_id
        OR (OLD.claimed_by IS NOT NULL AND NEW.claimed_by IS NOT NULL
            AND NEW.claimed_by <> OLD.claimed_by)
        OR (NEW.state <> OLD.state AND NEW.state <> 'decided'
            AND (OLD.state, NEW.state) NOT IN (('new', 'claimed'), ('returned', 'claimed'),
                ('escalated', 'claimed'), ('claimed', 'new'), ('claimed', 'waiting'),
                ('waiting', 'claimed'), ('waiting', 'new'), ('claimed', 'proposed'),
                ('proposed', 'returned'), ('claimed', 'escalated'), ('new', 'escalated')))
    THEN
        RAISE EXCEPTION 'the item cannot change so' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END $$;
CREATE TRIGGER guard_item BEFORE INSERT OR UPDATE ON operations.item
    FOR EACH ROW EXECUTE FUNCTION operations.guard_item();
