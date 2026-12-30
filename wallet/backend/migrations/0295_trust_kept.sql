-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
-- Amounts kept at a receiver and the end of a report (trust.md §4.6, §3.3). Every condition
-- under which an amount is kept is checked here; this module moves no money.

ALTER TABLE trust.report_payment
    ADD COLUMN completed_at timestamptz,
    ADD COLUMN wallet_id uuid,
    ADD COLUMN receiver_person boolean NOT NULL DEFAULT false,
    ADD COLUMN first_payment boolean NOT NULL DEFAULT false;

ALTER TABLE trust.fraud_report
    ADD COLUMN close_check_at timestamptz NOT NULL DEFAULT transaction_timestamp();
CREATE INDEX fraud_report_close ON trust.fraud_report (close_check_at) WHERE state = 'decided';

ALTER TABLE trust.report_step DROP CONSTRAINT report_step_step_check;
ALTER TABLE trust.report_step ADD CONSTRAINT report_step_step_check CHECK (step IN ('stop',
    'case', 'evidence', 'withdraw_case', 'join', 'dispute', 'recall', 'notice', 'sessions',
    'payer_code', 'phone_block', 'payee_block', 'keep', 'release', 'emergency_stop',
    'remove_phone', 'new_pin', 'replace_card', 'freeze_cards', 'waiting_time', 'recovery',
    'new_number', 'block_shop'));

CREATE OR REPLACE FUNCTION trust.guard_report_step() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF (NEW.report_id, NEW.case_no, NEW.step, NEW.target) IS DISTINCT FROM
        (OLD.report_id, OLD.case_no, OLD.step, OLD.target)
        OR (OLD.state <> 'repeating' AND NEW.state <> OLD.state
            AND OLD.step NOT IN ('join', 'release', 'keep')) THEN
        RAISE EXCEPTION 'an ended step stays' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;

CREATE OR REPLACE FUNCTION trust.guard_payment() RETURNS trigger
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
    ELSIF to_jsonb(NEW) - 'live' - 'cause_id' <> to_jsonb(OLD) - 'live' - 'cause_id'
        OR (NEW.live AND NOT OLD.live)
        OR (OLD.live AND NOT NEW.live AND NOT EXISTS (SELECT 1 FROM trust.fraud_report AS r
            WHERE r.id = NEW.report_id AND r.state = 'withdrawn')) THEN
        RAISE EXCEPTION 'a reported payment stays reported' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;

-- One row for each payment for which keeping was ever asked: a payment is kept once.
CREATE TABLE trust.kept_amount (
    cause_id uuid NOT NULL,
    movement_id uuid PRIMARY KEY,
    report_id uuid NOT NULL,
    -- The confirmation of the person with `approve`, handed on to `risk` unchanged.
    approval_id uuid NOT NULL,
    content text NOT NULL,
    request text NOT NULL,
    device_id uuid,
    session_id uuid NOT NULL,
    keep_window integer NOT NULL CHECK (keep_window BETWEEN 3600 AND 259200),
    keep_time integer NOT NULL CHECK (keep_time BETWEEN 3600 AND 259200),
    per_reporter integer NOT NULL CHECK (per_reporter BETWEEN 1 AND 5),
    receiver_id uuid NOT NULL,
    wallet_id uuid NOT NULL,
    state text NOT NULL DEFAULT 'asked'
        CHECK (state IN ('asked', 'kept', 'released', 'returned')),
    amount bigint CHECK (amount > 0),
    currency text,
    restriction_id uuid,
    ends_at timestamptz,
    asked_at timestamptz NOT NULL DEFAULT transaction_timestamp(),
    -- When to look whether it is free again.
    check_at timestamptz NOT NULL,
    FOREIGN KEY (report_id, movement_id) REFERENCES trust.report_payment,
    CHECK ((amount IS NULL) = (ends_at IS NULL)),
    CHECK ((amount IS NULL) = (restriction_id IS NULL)),
    CHECK ((amount IS NULL) = (currency IS NULL)),
    CHECK (state <> 'kept' OR amount IS NOT NULL),
    CHECK (state <> 'asked' OR amount IS NULL));
CREATE INDEX kept_amount_check ON trust.kept_amount (check_at) WHERE state IN ('asked', 'kept');
CREATE INDEX kept_amount_report ON trust.kept_amount (report_id);
CREATE INDEX kept_amount_receiver ON trust.kept_amount (receiver_id)
    WHERE state IN ('asked', 'kept');
SELECT kit.keep('trust.kept_amount', 'state');

-- The conditions of §4.6. A lock on the person makes two reports at one moment count each other.
CREATE FUNCTION trust.may_keep(p_report uuid, p_movement uuid, p_window integer, p_per integer)
RETURNS boolean LANGUAGE plpgsql VOLATILE SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    report trust.fraud_report;
    paid trust.report_payment;
BEGIN
    SELECT r.* INTO report FROM trust.fraud_report AS r WHERE r.id = p_report;
    SELECT p.* INTO paid FROM trust.report_payment AS p
        WHERE p.report_id = p_report AND p.movement_id = p_movement;
    IF report.id IS NULL OR paid.report_id IS NULL THEN
        RETURN false;
    END IF;
    PERFORM pg_advisory_xact_lock(7606, hashtext(report.party_id::text));
    RETURN report.state = 'open' AND report.entered_by <> 'staff'
        AND report.kind IN ('not_me', 'tricked')
        AND paid.live AND NOT paid.outside AND paid.first_payment AND paid.receiver_person
        AND paid.payee_id IS NOT NULL AND paid.payee_id <> report.party_id
        AND paid.wallet_id IS NOT NULL
        AND paid.completed_at IS NOT NULL AND paid.completed_at <= transaction_timestamp()
        AND paid.completed_at >= transaction_timestamp() - p_window * interval '1 second'
        -- Two false reports in 12 months (`TRS-058`).
        AND (SELECT count(*) FROM trust.report_decision AS d WHERE d.result = 'false_report'
            AND d.decided_at > transaction_timestamp() - interval '12 months'
            AND (d.party_id = report.party_id OR d.reported_by = report.reported_by)) < 2
        -- At most so many other kept amounts in 90 days.
        AND (SELECT count(*) FROM trust.kept_amount AS k
            JOIN trust.fraud_report AS o ON o.id = k.report_id
            WHERE o.party_id = report.party_id AND k.movement_id <> p_movement
            AND k.asked_at > transaction_timestamp() - interval '90 days'
            AND (k.state = 'asked' OR k.amount IS NOT NULL)) <= p_per;
END;
$$;
GRANT EXECUTE ON FUNCTION trust.may_keep(uuid, uuid, integer, integer) TO trust_write;

CREATE FUNCTION trust.guard_kept() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    report trust.fraud_report;
    paid trust.report_payment;
    holds boolean;
BEGIN
    SELECT r.* INTO report FROM trust.fraud_report AS r WHERE r.id = NEW.report_id;
    holds := report.state = 'open' OR report.result IS NOT DISTINCT FROM 'confirmed';
    SELECT p.* INTO paid FROM trust.report_payment AS p
        WHERE p.report_id = NEW.report_id AND p.movement_id = NEW.movement_id;
    IF TG_OP = 'INSERT' THEN
        IF NEW.state <> 'asked'
            OR NOT trust.may_keep(NEW.report_id, NEW.movement_id, NEW.keep_window,
                NEW.per_reporter)
            OR NEW.receiver_id IS DISTINCT FROM paid.payee_id
            OR NEW.wallet_id IS DISTINCT FROM paid.wallet_id THEN
            RAISE EXCEPTION 'not every condition of keeping holds' USING ERRCODE = 'WC003';
        END IF;
        RETURN NEW;
    END IF;
    IF (NEW.movement_id, NEW.report_id, NEW.approval_id, NEW.content, NEW.request,
        NEW.device_id, NEW.session_id, NEW.keep_window, NEW.keep_time, NEW.per_reporter,
        NEW.receiver_id, NEW.wallet_id, NEW.asked_at) IS DISTINCT FROM (OLD.movement_id,
        OLD.report_id, OLD.approval_id, OLD.content, OLD.request, OLD.device_id,
        OLD.session_id, OLD.keep_window, OLD.keep_time, OLD.per_reporter, OLD.receiver_id,
        OLD.wallet_id, OLD.asked_at) OR (NOT (OLD.state = 'asked' AND NEW.state = 'kept')
        AND (NEW.amount, NEW.currency, NEW.restriction_id, NEW.ends_at) IS DISTINCT FROM
            (OLD.amount, OLD.currency, OLD.restriction_id, OLD.ends_at)) THEN
        RAISE EXCEPTION 'what is kept does not change' USING ERRCODE = 'WC003';
    END IF;
    IF NEW.state = OLD.state THEN
        RETURN NEW;
    ELSIF OLD.state = 'asked' AND NEW.state = 'kept' THEN
        IF NOT holds OR NEW.currency IS DISTINCT FROM paid.currency
            OR NEW.amount IS NULL OR NEW.amount > paid.amount
            OR NEW.ends_at > transaction_timestamp() + OLD.keep_time * interval '1 second' THEN
            RAISE EXCEPTION 'no more than the payment and no longer than allowed'
                USING ERRCODE = 'WC003';
        END IF;
    ELSIF OLD.state = 'asked' AND NEW.state = 'released' THEN
        RETURN NEW;
    ELSIF OLD.state = 'kept' AND NEW.state IN ('released', 'returned') THEN
        IF holds AND NEW.state = 'released' AND OLD.ends_at > transaction_timestamp() THEN
            RAISE EXCEPTION 'a kept amount ends at its time' USING ERRCODE = 'WC003';
        END IF;
    ELSE
        RAISE EXCEPTION 'no way from % to %', OLD.state, NEW.state USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard_kept BEFORE INSERT OR UPDATE ON trust.kept_amount
    FOR EACH ROW EXECUTE FUNCTION trust.guard_kept();

CREATE FUNCTION trust.guard_close() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF EXISTS (SELECT 1 FROM trust.kept_amount AS k WHERE k.report_id = NEW.id
        AND k.state IN ('asked', 'kept')) THEN
        RAISE EXCEPTION 'money of the report has no end yet' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard_close BEFORE UPDATE ON trust.fraud_report
    FOR EACH ROW WHEN (NEW.state = 'closed') EXECUTE FUNCTION trust.guard_close();
