-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
-- Reports of fraud (trust.md §2.5, §3.3, §4.5). One live row for each lost payment, one
-- step `case` for each case of a report and one dispute step for each payment are keys here,
-- so that a report that comes twice or from two persons cannot double them.

CREATE TABLE trust.fraud_report (
    cause_id uuid NOT NULL,
    id uuid PRIMARY KEY DEFAULT uuidv7(),
    number bigint GENERATED ALWAYS AS IDENTITY (START WITH 1001) UNIQUE,
    -- Caller, operation and key of the request that made it.
    request text NOT NULL UNIQUE,
    party_id uuid NOT NULL,
    reported_by uuid NOT NULL,
    entered_by text NOT NULL CHECK (entered_by IN ('person', 'company', 'staff')),
    caller_proved boolean NOT NULL,
    kind text NOT NULL CHECK (kind IN ('not_me', 'tricked', 'secret_told', 'phone_stolen',
        'remote_access', 'false_shop', 'suspicious_contact', 'outlet_or_staff')),
    state text NOT NULL DEFAULT 'open'
        CHECK (state IN ('open', 'decided', 'withdrawn', 'closed')),
    result text CHECK (result IN ('confirmed', 'not_confirmed', 'false_report')),
    case_no integer NOT NULL DEFAULT 1,
    case_id uuid,
    created_at timestamptz NOT NULL DEFAULT transaction_timestamp(),
    decide_by timestamptz NOT NULL,
    decided_at timestamptz,
    withdrawn_by text,
    UNIQUE (id, party_id),
    CHECK ((state IN ('decided', 'closed')) = (result IS NOT NULL)),
    CHECK ((result IS NULL) = (decided_at IS NULL)),
    CHECK ((state = 'withdrawn') = (withdrawn_by IS NOT NULL)),
    CHECK (entered_by = 'staff' OR caller_proved));
CREATE INDEX fraud_report_party ON trust.fraud_report (party_id, number);
CREATE INDEX fraud_report_decided ON trust.fraud_report (decided_at) WHERE state = 'decided';
CREATE UNIQUE INDEX fraud_report_case ON trust.fraud_report (case_id) WHERE case_id IS NOT NULL;
SELECT kit.keep('trust.fraud_report', 'state');

CREATE TABLE trust.report_payment (
    cause_id uuid NOT NULL,
    report_id uuid NOT NULL,
    movement_id uuid NOT NULL,
    party_id uuid NOT NULL,
    -- Only the payer reports a payment.
    payer_id uuid NOT NULL CHECK (payer_id = party_id),
    amount bigint NOT NULL CHECK (amount > 0),
    currency text NOT NULL CHECK (currency ~ '^[A-Z]{3}$'),
    made_at timestamptz NOT NULL,
    outside boolean NOT NULL,
    -- A keyed hash of the receiver, so that reports of the same one are found.
    receiver bytea,
    payee_id uuid,
    -- False once the report is withdrawn: the payment can then be reported again.
    live boolean NOT NULL DEFAULT true,
    PRIMARY KEY (report_id, movement_id),
    FOREIGN KEY (report_id, party_id) REFERENCES trust.fraud_report (id, party_id),
    CHECK (NOT outside OR payee_id IS NULL));
CREATE UNIQUE INDEX report_payment_once ON trust.report_payment (movement_id) WHERE live;
CREATE INDEX report_payment_receiver ON trust.report_payment (receiver) WHERE live;
SELECT kit.keep('trust.report_payment', 'state');

-- What the person wrote and answered, sealed.
CREATE TABLE trust.report_fact (
    cause_id uuid NOT NULL,
    id uuid PRIMARY KEY DEFAULT uuidv7(),
    report_id uuid NOT NULL REFERENCES trust.fraud_report,
    request text NOT NULL UNIQUE,
    sealed bytea NOT NULL,
    at timestamptz NOT NULL DEFAULT transaction_timestamp());
CREATE INDEX report_fact_report ON trust.report_fact (report_id, at);
SELECT kit.keep('trust.report_fact', 'history');

CREATE TABLE trust.report_step (
    cause_id uuid NOT NULL,
    report_id uuid NOT NULL REFERENCES trust.fraud_report,
    case_no integer NOT NULL,
    step text NOT NULL CHECK (step IN ('stop', 'case', 'evidence', 'withdraw_case', 'join',
        'dispute', 'recall', 'notice', 'sessions', 'payer_code', 'phone_block', 'payee_block',
        'emergency_stop', 'remove_phone', 'new_pin', 'replace_card', 'freeze_cards',
        'waiting_time', 'recovery', 'new_number', 'block_shop')),
    -- The payment or the fact that the step is about; all zeros for the report itself.
    target uuid NOT NULL,
    state text NOT NULL
        CHECK (state IN ('done', 'offered', 'declined', 'repeating', 'not_possible')),
    reason_code text,
    reference text,
    count integer NOT NULL DEFAULT 0,
    next_at timestamptz NOT NULL DEFAULT transaction_timestamp(),
    at timestamptz NOT NULL DEFAULT transaction_timestamp(),
    PRIMARY KEY (report_id, case_no, step, target),
    CHECK (step <> 'case' OR state IN ('repeating', 'done')));
CREATE INDEX report_step_due ON trust.report_step (count, next_at) WHERE state = 'repeating';
CREATE UNIQUE INDEX report_step_dispute ON trust.report_step (report_id, target)
    WHERE step = 'dispute';
SELECT kit.keep('trust.report_step', 'state');

-- What was decided on each case of a report; a report that is opened again keeps it.
CREATE TABLE trust.report_decision (
    cause_id uuid NOT NULL,
    report_id uuid NOT NULL REFERENCES trust.fraud_report,
    case_no integer NOT NULL,
    party_id uuid NOT NULL,
    reported_by uuid NOT NULL,
    case_id uuid NOT NULL UNIQUE,
    result text NOT NULL CHECK (result IN ('confirmed', 'not_confirmed', 'false_report')),
    decided_at timestamptz NOT NULL DEFAULT transaction_timestamp(),
    PRIMARY KEY (report_id, case_no));
CREATE INDEX report_decision_false ON trust.report_decision (party_id, decided_at)
    WHERE result = 'false_report';
CREATE INDEX report_decision_false_by ON trust.report_decision (reported_by, decided_at)
    WHERE result = 'false_report';
SELECT kit.keep('trust.report_decision', 'history');

CREATE FUNCTION trust.guard_report() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF TG_OP = 'INSERT' THEN
        IF NEW.state <> 'open' OR NEW.case_no <> 1 OR NEW.case_id IS NOT NULL THEN
            RAISE EXCEPTION 'a report begins open' USING ERRCODE = 'WC003';
        END IF;
        RETURN NEW;
    END IF;
    IF (NEW.id, NEW.request, NEW.party_id, NEW.reported_by, NEW.entered_by, NEW.caller_proved,
        NEW.kind, NEW.created_at) IS DISTINCT FROM (OLD.id, OLD.request, OLD.party_id,
        OLD.reported_by, OLD.entered_by, OLD.caller_proved, OLD.kind, OLD.created_at) THEN
        RAISE EXCEPTION 'who reported what stays' USING ERRCODE = 'WC003';
    END IF;
    IF NEW.state = OLD.state THEN
        IF (NEW.case_no, NEW.result, NEW.decided_at, NEW.decide_by, NEW.withdrawn_by)
            IS DISTINCT FROM (OLD.case_no, OLD.result, OLD.decided_at, OLD.decide_by,
            OLD.withdrawn_by) OR (OLD.case_id IS NOT NULL
            AND NEW.case_id IS DISTINCT FROM OLD.case_id) THEN
            RAISE EXCEPTION 'a case and its result do not change' USING ERRCODE = 'WC003';
        END IF;
    ELSIF OLD.state = 'open' AND NEW.state = 'decided' THEN
        IF NEW.case_no <> OLD.case_no OR NEW.case_id IS NULL
            OR (OLD.case_id IS NOT NULL AND NEW.case_id <> OLD.case_id) THEN
            RAISE EXCEPTION 'a decision is of the case of the report' USING ERRCODE = 'WC003';
        END IF;
    ELSIF OLD.state = 'open' AND NEW.state = 'withdrawn' THEN
        IF EXISTS (SELECT 1 FROM trust.report_payment AS mine
            JOIN trust.report_payment AS other ON other.receiver = mine.receiver AND other.live
                AND other.party_id <> mine.party_id
            JOIN trust.fraud_report AS o ON o.id = other.report_id AND (o.state = 'open'
                OR o.created_at > transaction_timestamp() - interval '7 days')
            WHERE mine.report_id = NEW.id) THEN
            RAISE EXCEPTION 'others report the same receiver' USING ERRCODE = 'WC003';
        END IF;
    ELSIF OLD.state = 'decided' AND NEW.state = 'open' THEN
        IF NEW.case_no <> OLD.case_no + 1 OR NEW.case_id IS NOT NULL
            OR transaction_timestamp() > OLD.decided_at + interval '30 days' THEN
            RAISE EXCEPTION 'new facts open a linked case within 30 days' USING ERRCODE = 'WC003';
        END IF;
    ELSIF NOT (OLD.state = 'decided' AND NEW.state = 'closed') THEN
        RAISE EXCEPTION 'no way from % to %', OLD.state, NEW.state USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard_report BEFORE INSERT OR UPDATE ON trust.fraud_report
    FOR EACH ROW EXECUTE FUNCTION trust.guard_report();

CREATE FUNCTION trust.guard_payment() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF TG_OP = 'INSERT' THEN
        IF NOT NEW.live OR NEW.made_at > transaction_timestamp() THEN
            RAISE EXCEPTION 'a payment of the past is reported' USING ERRCODE = 'WC003';
        END IF;
        IF NOT EXISTS (SELECT 1 FROM trust.fraud_report AS r
                WHERE r.id = NEW.report_id AND r.state = 'open') THEN
            RAISE EXCEPTION 'payments go to an open report' USING ERRCODE = 'WC003';
        END IF;
        IF (SELECT count(*) FROM trust.report_payment AS p
                WHERE p.report_id = NEW.report_id) >= 20 THEN
            RAISE EXCEPTION 'a report names at most 20 payments' USING ERRCODE = 'WC003';
        END IF;
    ELSIF (NEW.report_id, NEW.movement_id, NEW.party_id, NEW.payer_id, NEW.amount,
        NEW.currency, NEW.made_at, NEW.outside, NEW.receiver, NEW.payee_id) IS DISTINCT FROM
        (OLD.report_id, OLD.movement_id, OLD.party_id, OLD.payer_id, OLD.amount, OLD.currency,
        OLD.made_at, OLD.outside, OLD.receiver, OLD.payee_id) OR (NEW.live AND NOT OLD.live)
        OR (OLD.live AND NOT NEW.live AND NOT EXISTS (SELECT 1 FROM trust.fraud_report AS r
            WHERE r.id = NEW.report_id AND r.state = 'withdrawn')) THEN
        RAISE EXCEPTION 'a reported payment stays reported' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard_payment BEFORE INSERT OR UPDATE ON trust.report_payment
    FOR EACH ROW EXECUTE FUNCTION trust.guard_payment();

-- A step that has ended stays so; only the joining of cases is asked again when more join.
CREATE FUNCTION trust.guard_report_step() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF (NEW.report_id, NEW.case_no, NEW.step, NEW.target) IS DISTINCT FROM
        (OLD.report_id, OLD.case_no, OLD.step, OLD.target)
        OR (OLD.state <> 'repeating' AND NEW.state <> OLD.state AND OLD.step <> 'join') THEN
        RAISE EXCEPTION 'an ended step stays' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard_report_step BEFORE UPDATE ON trust.report_step
    FOR EACH ROW EXECUTE FUNCTION trust.guard_report_step();
