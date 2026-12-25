-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
-- Closing of a relationship (ONB-070 to 076). Personal data: none here.

CREATE TABLE onboarding.closure (
    cause_id uuid NOT NULL,
    id uuid PRIMARY KEY,
    party_id text NOT NULL CHECK (party_id ~ '^pty_'),
    initiator text NOT NULL CHECK (initiator IN ('customer', 'institution')),
    reason_class text,
    state text NOT NULL CHECK (state IN ('waiting', 'cancelled', 'closing', 'closed')),
    requested_by text NOT NULL,
    second_by text,
    notice_ms bigint NOT NULL CHECK (notice_ms >= 0),
    effective_at timestamptz NOT NULL,
    restricted boolean NOT NULL DEFAULT false,
    restrict_asked_at timestamptz,
    held boolean NOT NULL DEFAULT false,
    finished boolean NOT NULL DEFAULT false,
    checked_at timestamptz,
    history_until timestamptz,
    tried_at timestamptz,
    created_at timestamptz NOT NULL DEFAULT date_trunc('milliseconds', transaction_timestamp()),
    version integer NOT NULL DEFAULT 1,
    CONSTRAINT by_customer CHECK (initiator <> 'customer' OR (requested_by = party_id
        AND second_by IS NULL AND coalesce(reason_class IN
        ('customer_choice', 'moved', 'cost', 'service', 'security_concern'), true))),
    CONSTRAINT by_institution CHECK (initiator <> 'institution' OR coalesce(reason_class IN
        ('legal_requirement', 'risk_decision', 'inactivity', 'breach_of_terms')
        AND second_by <> requested_by AND requested_by ~ '^stf_' AND second_by ~ '^stf_'
        AND notice_ms > 0, false)),
    CONSTRAINT waited CHECK (effective_at >= created_at + notice_ms * interval '1 millisecond'),
    CONSTRAINT nothing_left CHECK (NOT finished OR state IN ('cancelled', 'closed'))
);
-- One open closing for a party, also for two requests at once.
CREATE UNIQUE INDEX one_open_closure ON onboarding.closure (party_id)
    WHERE state IN ('waiting', 'closing');
CREATE INDEX closure_state ON onboarding.closure (state, id);
CREATE INDEX closure_work ON onboarding.closure (tried_at NULLS FIRST, id) WHERE NOT finished;
SELECT kit.keep('onboarding.closure', 'state');

CREATE TABLE onboarding.closure_step (
    cause_id uuid NOT NULL,
    closure_id uuid NOT NULL REFERENCES onboarding.closure,
    position integer NOT NULL,
    step text NOT NULL,
    key uuid NOT NULL,
    asked_at timestamptz,
    done_at timestamptz,
    PRIMARY KEY (closure_id, step),
    UNIQUE (closure_id, position),
    CONSTRAINT known_step CHECK ((position, step) IN ((1, 'wallets'), (2, 'cards'),
        (3, 'others'), (4, 'sessions'), (5, 'party'), (6, 'deletion'))),
    CONSTRAINT asked_first CHECK (done_at IS NULL OR asked_at IS NOT NULL)
);
SELECT kit.keep('onboarding.closure_step', 'state');

CREATE FUNCTION onboarding.guard_closure() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF TG_OP = 'INSERT' THEN
        IF NEW.state <> 'waiting' OR NEW.checked_at IS NOT NULL OR NEW.restricted THEN
            RAISE EXCEPTION 'a closing begins waiting' USING ERRCODE = 'WC003';
        END IF;
        -- Nobody dates a request back to shorten the wait.
        NEW.created_at := date_trunc('milliseconds', transaction_timestamp());
        RETURN NEW;
    END IF;
    IF NEW.party_id <> OLD.party_id OR NEW.initiator <> OLD.initiator
        OR NEW.reason_class IS DISTINCT FROM OLD.reason_class
        OR NEW.requested_by <> OLD.requested_by
        OR NEW.second_by IS DISTINCT FROM OLD.second_by OR NEW.notice_ms <> OLD.notice_ms
        OR NEW.effective_at <> OLD.effective_at OR NEW.created_at <> OLD.created_at
        OR (OLD.history_until IS NOT NULL
            AND NEW.history_until IS DISTINCT FROM OLD.history_until) THEN
        RAISE EXCEPTION 'this column does not change' USING ERRCODE = 'WC003';
    END IF;
    IF NEW.state = OLD.state THEN
        RETURN NEW;
    END IF;
    IF (OLD.state, NEW.state) NOT IN (('waiting', 'cancelled'), ('waiting', 'closing'),
        ('closing', 'closed')) THEN
        RAISE EXCEPTION 'this change of state is not drawn' USING ERRCODE = 'WC003';
    END IF;
    IF NEW.state = 'closing' AND NOT coalesce(NEW.effective_at <= transaction_timestamp()
        AND NEW.restricted AND NEW.checked_at >= NEW.effective_at, false) THEN
        RAISE EXCEPTION 'closing needs the wait and a second check' USING ERRCODE = 'WC003';
    END IF;
    IF NEW.state = 'closed' AND (NEW.history_until IS NULL OR 5 <> (SELECT count(*)
        FROM onboarding.closure_step AS s
        WHERE s.closure_id = NEW.id AND s.position <= 5 AND s.done_at IS NOT NULL)) THEN
        RAISE EXCEPTION 'closed needs every step' USING ERRCODE = 'WC003';
    END IF;
    NEW.version := OLD.version + 1;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard_closure BEFORE INSERT OR UPDATE ON onboarding.closure
    FOR EACH ROW EXECUTE FUNCTION onboarding.guard_closure();

-- A step is saved with its key before it is asked, and done in its order.
CREATE FUNCTION onboarding.guard_closure_step() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    of_state text;
BEGIN
    SELECT c.state INTO of_state FROM onboarding.closure AS c WHERE c.id = NEW.closure_id;
    IF TG_OP = 'INSERT' THEN
        IF of_state IS DISTINCT FROM 'closing' OR NEW.asked_at IS NOT NULL
            OR NEW.done_at IS NOT NULL THEN
            RAISE EXCEPTION 'a step belongs to a closing that runs' USING ERRCODE = 'WC003';
        END IF;
        RETURN NEW;
    END IF;
    IF NEW.closure_id <> OLD.closure_id OR NEW.step <> OLD.step OR NEW.position <> OLD.position
        OR NEW.key <> OLD.key OR (OLD.asked_at IS NOT NULL AND NEW.asked_at IS NULL)
        OR (OLD.done_at IS NOT NULL AND NEW.done_at IS DISTINCT FROM OLD.done_at) THEN
        RAISE EXCEPTION 'this column does not change' USING ERRCODE = 'WC003';
    END IF;
    IF OLD.done_at IS NULL AND NEW.done_at IS NOT NULL AND (OLD.asked_at IS NULL
        OR EXISTS (SELECT 1 FROM onboarding.closure_step AS s WHERE s.closure_id = NEW.closure_id
            AND s.position < NEW.position AND s.done_at IS NULL)
        OR (NEW.position = 6 AND of_state IS DISTINCT FROM 'closed')) THEN
        RAISE EXCEPTION 'a step is done in its order' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard_closure_step BEFORE INSERT OR UPDATE ON onboarding.closure_step
    FOR EACH ROW EXECUTE FUNCTION onboarding.guard_closure_step();
