-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- The audit log (OPS-070 to 078): only added, chained by hash. Number, time and hashes
-- are set here, whoever writes. No program account can change or remove an entry.
CREATE TABLE operations.audit (
    seq bigint PRIMARY KEY CHECK (seq >= 1),
    id text NOT NULL UNIQUE CHECK (id ~ '^aud_[0-9a-hjkmnp-tv-z]{26}$'),
    at timestamptz NOT NULL,
    actor_kind text NOT NULL CHECK (actor_kind IN ('staff', 'customer', 'system')),
    actor_id text NOT NULL CHECK (actor_id <> ''),
    role text,
    channel text NOT NULL,
    action text NOT NULL CHECK (action <> ''),
    subject_ids text[] NOT NULL CHECK (cardinality(subject_ids) <= 20),
    party_id text NOT NULL,
    reason_code text,
    reason_ref text,
    result text NOT NULL CHECK (result = 'ok' OR result ~ '^WLT-[0-9]{4}$'),
    old_state text,
    new_state text,
    restriction text NOT NULL CHECK (restriction IN ('', 'aml', 'insider')),
    previous_hash bytea NOT NULL,
    hash bytea NOT NULL,
    cause_id uuid NOT NULL
);
CREATE INDEX audit_list ON operations.audit (restriction, party_id, seq);
CREATE INDEX audit_actor ON operations.audit (restriction, party_id, actor_id, seq);
CREATE INDEX audit_action ON operations.audit (restriction, party_id, action, seq);
CREATE INDEX audit_role ON operations.audit (restriction, party_id, role, seq);
CREATE INDEX audit_result ON operations.audit (restriction, party_id, result, seq);
CREATE INDEX audit_reason ON operations.audit (restriction, party_id, reason_code, seq);
CREATE INDEX audit_at ON operations.audit (restriction, party_id, at);
CREATE INDEX audit_subject ON operations.audit USING gin (subject_ids);
SELECT kit.keep('operations.audit', 'history');

CREATE FUNCTION operations.audit_digest(a operations.audit) RETURNS bytea
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT sha256(convert_to(jsonb_build_array(a.seq, a.id,
        (extract(epoch FROM a.at) * 1000000)::bigint, a.actor_kind, a.actor_id, a.role,
        a.channel, a.action, a.subject_ids, a.party_id, a.reason_code, a.reason_ref,
        a.result, a.old_state, a.new_state, a.restriction, a.cause_id,
        encode(a.previous_hash, 'hex'))::text, 'UTF8'));
$$;
GRANT EXECUTE ON FUNCTION operations.audit_digest(operations.audit)
    TO operations_write, operations_read;

-- The lock lets entries join the chain one after the other until the transaction ends.
CREATE FUNCTION operations.chain_audit() RETURNS trigger
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    last_seq bigint;
    last_hash bytea;
BEGIN
    PERFORM pg_advisory_xact_lock(7382, 0);
    SELECT a.seq, a.hash INTO last_seq, last_hash FROM operations.audit AS a
    ORDER BY a.seq DESC LIMIT 1;
    NEW.seq := coalesce(last_seq, 0) + 1;
    NEW.previous_hash := coalesce(last_hash, decode('', 'hex'));
    NEW.at := clock_timestamp();
    NEW.cause_id := kit.current_cause();
    NEW.hash := operations.audit_digest(NEW);
    RETURN NEW;
END $$;
CREATE TRIGGER chain_audit BEFORE INSERT ON operations.audit
    FOR EACH ROW EXECUTE FUNCTION operations.chain_audit();
