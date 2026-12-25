-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- The state of one rebuild: a database of its own, made empty for it. The program signs in as
-- wallet_recovery; it may add, it may not remove, and it may change only the columns named here
-- (RCV-005, RCV-007).

CREATE SCHEMA recovery;
GRANT USAGE ON SCHEMA recovery TO wallet_recovery;

-- One database holds one run.
CREATE TABLE recovery.run (
    one boolean PRIMARY KEY DEFAULT true CHECK (one),
    cell text NOT NULL,
    new_cell text NOT NULL,
    root bigint NOT NULL CHECK (root >= 1),
    root_hash bytea NOT NULL CHECK (octet_length(root_hash) = 32),
    CONSTRAINT run_new_cell CHECK (new_cell <> cell)
);

-- A proof counts for one movement, and a movement has one proof (RCV-005).
CREATE TABLE recovery.used_proof (
    reference text PRIMARY KEY,
    movement uuid NOT NULL UNIQUE
);

CREATE TABLE recovery.movement (
    id uuid PRIMARY KEY,
    journal uuid UNIQUE,
    decision text NOT NULL CHECK (decision IN ('apply', 'left', 'waiting')),
    reason text NOT NULL DEFAULT '',
    applied boolean NOT NULL DEFAULT false,
    CONSTRAINT movement_journal CHECK ((decision = 'apply') = (journal IS NOT NULL)),
    CONSTRAINT movement_applied CHECK (decision = 'apply' OR NOT applied)
);
CREATE INDEX movement_open ON recovery.movement (id) WHERE decision = 'apply' AND NOT applied;

-- Nothing is applied without a proof that was taken for it, and a decision is not taken back:
-- only what waits can still be decided.
CREATE FUNCTION recovery.decision_stays() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    IF TG_OP = 'UPDATE' AND (NEW.id <> OLD.id OR (OLD.applied AND NOT NEW.applied)
        OR (OLD.decision <> 'waiting'
            AND (NEW.decision, NEW.journal) IS DISTINCT FROM (OLD.decision, OLD.journal)))
    THEN RAISE EXCEPTION 'a decision is not taken back' USING ERRCODE = 'check_violation';
    END IF;
    IF NEW.decision = 'apply'
        AND NOT EXISTS (SELECT FROM recovery.used_proof p WHERE p.movement = NEW.id)
    THEN RAISE EXCEPTION 'no movement without a proof' USING ERRCODE = 'check_violation';
    END IF;
    RETURN NEW;
END $$;
CREATE TRIGGER decision_stays BEFORE INSERT OR UPDATE ON recovery.movement
    FOR EACH ROW EXECUTE FUNCTION recovery.decision_stays();

GRANT SELECT, INSERT ON ALL TABLES IN SCHEMA recovery TO wallet_recovery;
GRANT UPDATE (journal, decision, reason, applied) ON recovery.movement TO wallet_recovery;
