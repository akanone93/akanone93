-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- Approvals and their evidence (identity.md §2.5, §3.5). What is stored never changes; a change
-- of state is an added row. One reference is one approval, and an approval is used once.

CREATE TABLE identity.approval (
    id uuid PRIMARY KEY,
    reference text NOT NULL UNIQUE CHECK (reference ~ '^[A-Za-z0-9_-]{1,64}$'),
    kind text NOT NULL CHECK (kind IN ('payment', 'change', 'request')),
    subject text NOT NULL CHECK (char_length(subject) BETWEEN 1 AND 100),
    party_id uuid NOT NULL REFERENCES identity.access (party_id),
    level text NOT NULL CHECK (level IN ('approve', 'approve_plus')),
    content text CHECK (octet_length(content) <= 8192),
    content_hash bytea NOT NULL CHECK (octet_length(content_hash) = 32),
    session_id uuid REFERENCES identity.session (id),
    created_at timestamptz NOT NULL DEFAULT transaction_timestamp(),
    expires_at timestamptz NOT NULL,
    cause_id uuid NOT NULL,
    CHECK (expires_at <= created_at + interval '5 minutes'),
    CHECK (kind <> 'payment' OR content IS NULL)
);
COMMENT ON TABLE identity.approval IS 'What a person was asked to confirm.';
CREATE INDEX approval_by_party ON identity.approval (party_id, created_at DESC);
SELECT kit.keep('identity.approval', 'history');

CREATE TABLE identity.approval_state (
    no bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    approval_id uuid NOT NULL REFERENCES identity.approval (id),
    state text NOT NULL CHECK (state IN ('review', 'open', 'partial', 'granted', 'used',
        'refused', 'cancelled', 'expired')),
    at timestamptz NOT NULL DEFAULT transaction_timestamp(),
    cause_id uuid NOT NULL
);
COMMENT ON TABLE identity.approval_state IS 'The states through which an approval went.';
CREATE INDEX approval_state_by ON identity.approval_state (approval_id, no DESC);
CREATE UNIQUE INDEX approval_ends_once ON identity.approval_state (approval_id)
    WHERE state IN ('used', 'refused', 'cancelled', 'expired');
SELECT kit.keep('identity.approval_state', 'history');

CREATE FUNCTION identity.guard_approval_state() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    was text;
    of record;
BEGIN
    PERFORM pg_advisory_xact_lock(hashtextextended(NEW.approval_id::text, 1));
    SELECT s.state INTO was FROM identity.approval_state AS s
    WHERE s.approval_id = NEW.approval_id ORDER BY s.no DESC LIMIT 1;
    -- Nothing leads out of a review towards a use: no staff decides an approval here yet.
    IF NOT ((was IS NULL AND NEW.state IN ('open', 'review'))
        OR (was = 'review' AND NEW.state IN ('refused', 'cancelled', 'expired'))
        OR (was = 'open' AND NEW.state IN ('partial', 'granted', 'used', 'refused',
            'cancelled', 'expired'))
        OR (was = 'partial' AND NEW.state IN ('granted', 'refused', 'cancelled', 'expired'))
        OR (was = 'granted' AND NEW.state IN ('used', 'cancelled', 'expired'))) THEN
        RAISE EXCEPTION 'state of an approval refused' USING ERRCODE = 'WC003';
    END IF;
    IF NEW.state IN ('granted', 'used') THEN
        SELECT a.expires_at, x.state AS access INTO of FROM identity.approval AS a
        JOIN identity.access AS x ON x.party_id = a.party_id
        WHERE a.id = NEW.approval_id FOR SHARE OF x;
        IF of.access <> 'open' OR transaction_timestamp() >= of.expires_at THEN
            RAISE EXCEPTION 'the approval cannot be used' USING ERRCODE = 'WC003';
        END IF;
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard BEFORE INSERT ON identity.approval_state
    FOR EACH ROW EXECUTE FUNCTION identity.guard_approval_state();
ALTER TABLE identity.approval_state ENABLE ALWAYS TRIGGER guard;

CREATE TABLE identity.evidence (
    approval_id uuid PRIMARY KEY REFERENCES identity.approval (id),
    operation text NOT NULL CHECK (char_length(operation) BETWEEN 1 AND 100),
    action_key uuid NOT NULL,
    movement_id uuid,
    methods text[] NOT NULL CHECK (cardinality(methods) > 0),
    level text NOT NULL CHECK (level IN ('approve', 'approve_plus')),
    evidence_hash bytea NOT NULL CHECK (octet_length(evidence_hash) = 32),
    person_copy bytea NOT NULL CHECK (octet_length(person_copy) BETWEEN 29 AND 65536),
    watch_copy bytea NOT NULL CHECK (octet_length(watch_copy) BETWEEN 82 AND 65536),
    open_for uuid,
    used_at timestamptz NOT NULL DEFAULT transaction_timestamp(),
    cause_id uuid NOT NULL,
    CHECK (level = 'approve' OR cardinality(methods) > 1)
);
COMMENT ON TABLE identity.evidence IS 'The evidence of each used approval, twice sealed.';
CREATE INDEX evidence_open ON identity.evidence (open_for) WHERE open_for IS NOT NULL;
SELECT kit.keep('identity.evidence', 'state');

CREATE FUNCTION identity.guard_evidence() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF TG_OP = 'INSERT' THEN
        IF NOT EXISTS (SELECT FROM identity.approval_state AS s
                WHERE s.approval_id = NEW.approval_id AND s.state = 'used')
            OR NEW.open_for IS DISTINCT FROM NEW.movement_id THEN
            RAISE EXCEPTION 'evidence without a use' USING ERRCODE = 'WC003';
        END IF;
        NEW.used_at := transaction_timestamp();
    ELSIF NEW.open_for IS NOT NULL OR to_jsonb(NEW) - '{open_for,cause_id}'::text[]
            IS DISTINCT FROM to_jsonb(OLD) - '{open_for,cause_id}'::text[] THEN
        RAISE EXCEPTION 'evidence is fixed' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard BEFORE INSERT OR UPDATE ON identity.evidence
    FOR EACH ROW EXECUTE FUNCTION identity.guard_evidence();
ALTER TABLE identity.evidence ENABLE ALWAYS TRIGGER guard;

-- No approval is used without its evidence: checked when the transaction commits.
CREATE FUNCTION identity.need_evidence() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF NOT EXISTS (SELECT FROM identity.evidence AS e WHERE e.approval_id = NEW.approval_id) THEN
        RAISE EXCEPTION 'used without evidence' USING ERRCODE = 'WC003';
    END IF;
    RETURN NULL;
END;
$$;
CREATE CONSTRAINT TRIGGER needs_evidence AFTER INSERT ON identity.approval_state
    DEFERRABLE INITIALLY DEFERRED
    FOR EACH ROW WHEN (NEW.state = 'used') EXECUTE FUNCTION identity.need_evidence();
ALTER TABLE identity.approval_state ENABLE ALWAYS TRIGGER needs_evidence;

CREATE TABLE identity.approval_proof (
    approval_id uuid NOT NULL REFERENCES identity.approval (id),
    device_id uuid NOT NULL REFERENCES identity.device (id),
    sealed bytea NOT NULL CHECK (octet_length(sealed) BETWEEN 29 AND 32768),
    cause_id uuid NOT NULL,
    PRIMARY KEY (approval_id, device_id)
);
COMMENT ON TABLE identity.approval_proof IS 'Checked proofs that wait for a second one.';
SELECT kit.keep('identity.approval_proof', 'history');

CREATE TABLE identity.question (
    approval_id uuid PRIMARY KEY REFERENCES identity.approval (id),
    asked_device uuid REFERENCES identity.device (id),
    channel text NOT NULL CHECK (channel IN ('app', 'browser')),
    asked_at timestamptz NOT NULL DEFAULT transaction_timestamp(),
    cause_id uuid NOT NULL
);
COMMENT ON TABLE identity.question IS 'Approvals that ask another phone.';
SELECT kit.keep('identity.question', 'history');

CREATE TABLE identity.evidence_read (
    id uuid PRIMARY KEY DEFAULT uuidv7(),
    approval_id uuid NOT NULL REFERENCES identity.evidence (approval_id),
    movement_id uuid NOT NULL,
    at timestamptz NOT NULL DEFAULT transaction_timestamp(),
    cause_id uuid NOT NULL
);
COMMENT ON TABLE identity.evidence_read IS 'Each reading of evidence.';
CREATE INDEX evidence_read_by ON identity.evidence_read (approval_id);
SELECT kit.keep('identity.evidence_read', 'history');

CREATE TABLE identity.approval_refused (
    id uuid PRIMARY KEY DEFAULT uuidv7(),
    party_id uuid NOT NULL,
    operation text NOT NULL CHECK (char_length(operation) BETWEEN 1 AND 100),
    reason text NOT NULL CHECK (reason ~ '^[a-z][a-z0-9_]{0,63}$'),
    -- Keyed hash of the request and the reason.
    request bytea CHECK (octet_length(request) = 32),
    at timestamptz NOT NULL DEFAULT transaction_timestamp(),
    cause_id uuid NOT NULL
);
COMMENT ON TABLE identity.approval_refused IS 'For the watch: why a confirmation was refused.';
CREATE INDEX approval_refused_by ON identity.approval_refused (party_id, id DESC);
SELECT kit.keep('identity.approval_refused', 'history');

-- A blocked or closed access takes its waiting approvals with it.
CREATE FUNCTION identity.cancel_approvals() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    INSERT INTO identity.approval_state (approval_id, state)
    SELECT a.id, 'cancelled' FROM identity.approval AS a
    WHERE a.party_id = NEW.party_id AND a.created_at > transaction_timestamp() - interval '1 day'
        AND (SELECT s.state FROM identity.approval_state AS s WHERE s.approval_id = a.id
            ORDER BY s.no DESC LIMIT 1) IN ('review', 'open', 'partial', 'granted');
    RETURN NULL;
END;
$$;
CREATE TRIGGER cancel_approvals AFTER UPDATE OF state ON identity.access
    FOR EACH ROW WHEN (NEW.state <> OLD.state AND NEW.state <> 'open')
    EXECUTE FUNCTION identity.cancel_approvals();
ALTER TABLE identity.access ENABLE ALWAYS TRIGGER cancel_approvals;
