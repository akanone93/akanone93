-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- Automatic payment (§2.6, §3.4, §3.5). This module moves no money: a run rests on a mandate
-- of movement and is paid through a purchase. What protects the customer stands here.

-- An approval of the customer counts once (PMT-042, PMT-083).
CREATE TABLE payment.used_approval (
    cause_id uuid NOT NULL,
    approval_id text PRIMARY KEY CHECK (approval_id ~ '^apr_[0-9a-z]{26}$')
);
SELECT kit.keep('payment.used_approval', 'history');

-- Mandates that have ended here and that movement is to be told of.
CREATE TABLE payment.ended_mandate (
    cause_id uuid NOT NULL,
    mandate_id text PRIMARY KEY CHECK (mandate_id ~ '^mnd_[0-9a-z]{26}$'),
    told boolean NOT NULL DEFAULT false
);
SELECT kit.keep('payment.ended_mandate', 'state');
CREATE INDEX ended_mandate_open ON payment.ended_mandate (mandate_id) WHERE NOT told;

CREATE TABLE payment.auto_pay (
    cause_id uuid NOT NULL,
    id uuid PRIMARY KEY,
    saved_id text NOT NULL REFERENCES payment.saved_biller (id),
    party_id text NOT NULL CHECK (party_id ~ '^pty_[0-9a-z]{26}$'),
    biller_id text NOT NULL REFERENCES payment.biller (id),
    reference_ref text NOT NULL CHECK (reference_ref ~ '^xac_[0-9a-z]{26}$'),
    reference_hash bytea NOT NULL CHECK (octet_length(reference_hash) = 32),
    source_kind text NOT NULL CHECK (source_kind IN ('wallet', 'account')),
    source_id text NOT NULL CHECK (source_id ~ '^[0-9a-z_-]{1,64}$'),
    amount_limit bigint NOT NULL CHECK (amount_limit > 0),
    currency text NOT NULL CHECK (currency ~ '^[A-Z]{3}$'),
    mandate_id text NOT NULL UNIQUE CHECK (mandate_id ~ '^mnd_[0-9a-z]{26}$'),
    approval_id text NOT NULL,
    state text NOT NULL DEFAULT 'active' CHECK (state IN ('active', 'paused', 'cancelled')),
    failures integer NOT NULL DEFAULT 0 CHECK (failures >= 0),
    looked_at timestamptz,
    looked_on date,
    created_at timestamptz NOT NULL DEFAULT transaction_timestamp()
);
SELECT kit.keep('payment.auto_pay', 'state');
CREATE UNIQUE INDEX auto_pay_once ON payment.auto_pay (saved_id) WHERE state <> 'cancelled';
CREATE INDEX auto_pay_party ON payment.auto_pay (party_id, saved_id, created_at);
CREATE INDEX auto_pay_look ON payment.auto_pay (looked_at NULLS FIRST) WHERE state = 'active';
CREATE INDEX auto_pay_biller ON payment.auto_pay (biller_id);

CREATE TABLE payment.auto_run (
    cause_id uuid NOT NULL,
    id uuid PRIMARY KEY,
    auto_id uuid NOT NULL REFERENCES payment.auto_pay (id),
    number integer NOT NULL CHECK (number > 0),
    bill_key bytea NOT NULL CHECK (octet_length(bill_key) = 32),
    amount bigint NOT NULL CHECK (amount > 0),
    currency text NOT NULL CHECK (currency ~ '^[A-Z]{3}$'),
    noticed_on date NOT NULL,
    pay_date date NOT NULL,
    state text NOT NULL DEFAULT 'noticed'
        CHECK (state IN ('noticed', 'skipped', 'submitted', 'paid', 'failed')),
    attempt integer NOT NULL DEFAULT 0 CHECK (attempt BETWEEN 0 AND 6),
    purchase_id uuid REFERENCES payment.purchase (id),
    -- What movement said to the sending, where it refused.
    answer text CHECK (answer IN ('unfunded', 'refused')),
    reason text CHECK (reason ~ '^[a-z0-9_]{1,64}$'),
    looked_at timestamptz,
    created_at timestamptz NOT NULL DEFAULT transaction_timestamp(),
    CHECK (pay_date > noticed_on),
    CHECK (state NOT IN ('submitted', 'paid') OR purchase_id IS NOT NULL),
    -- One bill is one run (PMT-045).
    UNIQUE (auto_id, bill_key),
    UNIQUE (auto_id, number)
);
SELECT kit.keep('payment.auto_run', 'state');
CREATE INDEX auto_run_open ON payment.auto_run (looked_at NULLS FIRST)
    WHERE state IN ('noticed', 'submitted');
CREATE INDEX auto_run_purchase ON payment.auto_run (purchase_id);

CREATE FUNCTION payment.party_stopped(p_party text) RETURNS boolean
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT EXISTS (SELECT 1 FROM payment.stopped_party s WHERE s.party_id = p_party AND s.stopped)
$$;
GRANT EXECUTE ON FUNCTION payment.party_stopped(text) TO payment_write;

-- §3.4. Who is paid never changes; the limit, the source and the mandate change only with a
-- new approval, and an approval counts once.
CREATE FUNCTION payment.guard_auto_pay() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF TG_OP = 'INSERT' THEN
        IF NEW.state <> 'active' OR NEW.failures <> 0 OR payment.party_stopped(NEW.party_id)
            OR NOT EXISTS (SELECT 1 FROM payment.saved_biller s
                JOIN payment.biller b ON b.id = s.biller_id
                WHERE s.id = NEW.saved_id AND NOT s.removed AND s.party_id = NEW.party_id
                    AND s.biller_id = NEW.biller_id AND s.reference_ref = NEW.reference_ref
                    AND s.reference_hash = NEW.reference_hash AND b.reads_bill
                    AND b.currency = NEW.currency AND b.state <> 'stopped') THEN
            RAISE EXCEPTION 'no automatic payment for this' USING ERRCODE = 'WC003';
        END IF;
        INSERT INTO payment.used_approval (approval_id) VALUES (NEW.approval_id);
        RETURN NEW;
    END IF;
    IF ROW(NEW.id, NEW.saved_id, NEW.party_id, NEW.biller_id, NEW.reference_ref,
        NEW.reference_hash, NEW.currency, NEW.created_at) IS DISTINCT FROM
        ROW(OLD.id, OLD.saved_id, OLD.party_id, OLD.biller_id, OLD.reference_ref,
        OLD.reference_hash, OLD.currency, OLD.created_at) THEN
        RAISE EXCEPTION 'who is paid stays' USING ERRCODE = 'WC003';
    END IF;
    IF OLD.state = 'cancelled' AND ROW(NEW.state, NEW.amount_limit, NEW.source_kind,
        NEW.source_id, NEW.mandate_id, NEW.approval_id) IS DISTINCT FROM ROW(OLD.state,
        OLD.amount_limit, OLD.source_kind, OLD.source_id, OLD.mandate_id, OLD.approval_id) THEN
        RAISE EXCEPTION 'cancelled is final' USING ERRCODE = 'WC003';
    END IF;
    IF NEW.approval_id <> OLD.approval_id THEN
        INSERT INTO payment.used_approval (approval_id) VALUES (NEW.approval_id);
    ELSIF ROW(NEW.amount_limit, NEW.source_kind, NEW.source_id, NEW.mandate_id)
        IS DISTINCT FROM ROW(OLD.amount_limit, OLD.source_kind, OLD.source_id, OLD.mandate_id)
    THEN
        RAISE EXCEPTION 'a change needs a new approval' USING ERRCODE = 'WC003';
    END IF;
    IF OLD.state = 'paused' AND NEW.state = 'active' AND (payment.party_stopped(NEW.party_id)
        OR EXISTS (SELECT 1 FROM payment.biller b
            WHERE b.id = NEW.biller_id AND b.state = 'stopped')) THEN
        RAISE EXCEPTION 'it cannot go on' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard BEFORE INSERT OR UPDATE ON payment.auto_pay
    FOR EACH ROW EXECUTE FUNCTION payment.guard_auto_pay();

CREATE FUNCTION payment.end_mandates() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF NEW.state = 'cancelled' AND OLD.state <> 'cancelled' THEN
        INSERT INTO payment.ended_mandate (mandate_id) VALUES (NEW.mandate_id)
            ON CONFLICT (mandate_id) DO NOTHING;
    ELSIF NEW.mandate_id <> OLD.mandate_id THEN
        INSERT INTO payment.ended_mandate (mandate_id) VALUES (OLD.mandate_id)
            ON CONFLICT (mandate_id) DO NOTHING;
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER end_mandates AFTER UPDATE ON payment.auto_pay
    FOR EACH ROW EXECUTE FUNCTION payment.end_mandates();

-- Removing a saved biller ends its automatic payment (§3.4).
CREATE FUNCTION payment.cancel_removed() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF NEW.removed AND NOT OLD.removed THEN
        UPDATE payment.auto_pay SET state = 'cancelled'
            WHERE saved_id = NEW.id AND state <> 'cancelled';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER cancel_removed AFTER UPDATE ON payment.saved_biller
    FOR EACH ROW EXECUTE FUNCTION payment.cancel_removed();

-- A party that is not `active` has no running automatic payment (PMT-048).
CREATE FUNCTION payment.pause_stopped() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF NEW.stopped THEN
        UPDATE payment.auto_pay SET state = 'paused'
            WHERE party_id = NEW.party_id AND state = 'active';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER pause_stopped AFTER INSERT OR UPDATE ON payment.stopped_party
    FOR EACH ROW EXECUTE FUNCTION payment.pause_stopped();

-- §3.5, and what a sending needs: the set-up runs, the bill is within the limit, the purchase
-- is of exactly this bill and payee, and no other attempt is open (PMT-044, PMT-045, PMT-047).
CREATE FUNCTION payment.guard_run() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    a payment.auto_pay;
    p payment.purchase;
BEGIN
    IF TG_OP = 'INSERT' THEN
        SELECT x.* INTO a FROM payment.auto_pay x WHERE x.id = NEW.auto_id FOR SHARE;
        IF NEW.state <> 'noticed' OR NEW.attempt <> 0 OR NEW.purchase_id IS NOT NULL
            OR a.state IS DISTINCT FROM 'active' OR a.currency <> NEW.currency THEN
            RAISE EXCEPTION 'a run begins noticed' USING ERRCODE = 'WC003';
        END IF;
        RETURN NEW;
    END IF;
    IF ROW(NEW.id, NEW.auto_id, NEW.number, NEW.bill_key, NEW.currency, NEW.created_at)
        IS DISTINCT FROM
        ROW(OLD.id, OLD.auto_id, OLD.number, OLD.bill_key, OLD.currency, OLD.created_at) THEN
        RAISE EXCEPTION 'the run stays of its bill' USING ERRCODE = 'WC003';
    END IF;
    IF OLD.state IN ('skipped', 'paid', 'failed') AND ROW(NEW.state, NEW.amount, NEW.attempt,
        NEW.purchase_id, NEW.reason) IS DISTINCT FROM
        ROW(OLD.state, OLD.amount, OLD.attempt, OLD.purchase_id, OLD.reason) THEN
        RAISE EXCEPTION 'the run has ended' USING ERRCODE = 'WC003';
    END IF;
    IF NOT (OLD.state = 'noticed' AND NEW.state = 'noticed')
        AND ROW(NEW.amount, NEW.pay_date, NEW.noticed_on)
            IS DISTINCT FROM ROW(OLD.amount, OLD.pay_date, OLD.noticed_on) THEN
        RAISE EXCEPTION 'what was announced stays' USING ERRCODE = 'WC003';
    END IF;
    IF NEW.attempt NOT IN (OLD.attempt, OLD.attempt + 1)
        OR (NEW.purchase_id IS DISTINCT FROM OLD.purchase_id AND NEW.state <> 'submitted') THEN
        RAISE EXCEPTION 'one attempt after another' USING ERRCODE = 'WC003';
    END IF;
    IF NEW.state = OLD.state THEN
        RETURN NEW;
    END IF;
    IF (OLD.state, NEW.state) NOT IN (('noticed', 'skipped'), ('noticed', 'submitted'),
        ('noticed', 'failed'), ('submitted', 'paid'), ('submitted', 'noticed'),
        ('submitted', 'failed')) THEN
        RAISE EXCEPTION 'the run cannot take this state' USING ERRCODE = 'WC003';
    END IF;
    SELECT x.* INTO p FROM payment.purchase x WHERE x.id = NEW.purchase_id;
    IF NEW.state = 'submitted' THEN
        SELECT x.* INTO a FROM payment.auto_pay x WHERE x.id = NEW.auto_id FOR SHARE;
        IF a.state <> 'active' OR payment.party_stopped(a.party_id)
            OR NEW.amount > a.amount_limit OR NEW.attempt <> OLD.attempt + 1
            OR p.id IS NULL OR p.state <> 'prepared' OR p.party_id <> a.party_id
            OR p.biller_id <> a.biller_id OR p.target_hash <> a.reference_hash
            OR p.bill_key <> NEW.bill_key OR p.amount <> NEW.amount
            OR p.currency <> NEW.currency
            OR EXISTS (SELECT 1 FROM payment.purchase q WHERE q.bill_key = NEW.bill_key
                AND q.party_id = a.party_id AND q.state = 'succeeded') THEN
            RAISE EXCEPTION 'this run may not be sent' USING ERRCODE = 'WC003';
        END IF;
    ELSIF NEW.state = 'paid' THEN
        IF p.state IS DISTINCT FROM 'succeeded' THEN
            RAISE EXCEPTION 'the payment has not completed' USING ERRCODE = 'WC003';
        END IF;
    ELSIF OLD.state = 'submitted' THEN
        IF p.state NOT IN ('failed', 'abandoned')
            OR (NEW.state = 'noticed' AND OLD.answer IS DISTINCT FROM 'unfunded') THEN
            RAISE EXCEPTION 'the attempt is still open' USING ERRCODE = 'WC003';
        END IF;
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard BEFORE INSERT OR UPDATE ON payment.auto_run
    FOR EACH ROW EXECUTE FUNCTION payment.guard_run();

-- Ends a run and counts failures in a row; at `p_pause_after`, and for a stopped biller, the
-- set-up pauses (PMT-046, §3.4). False where the run had ended already.
CREATE FUNCTION payment.close_run(p_run uuid, p_state text, p_reason text, p_pause_after int)
    RETURNS boolean
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    v_auto uuid;
BEGIN
    SELECT r.auto_id INTO v_auto FROM payment.auto_run r WHERE r.id = p_run;
    PERFORM 1 FROM payment.auto_pay a WHERE a.id = v_auto FOR NO KEY UPDATE;
    UPDATE payment.auto_run SET state = p_state, reason = p_reason
        WHERE id = p_run AND state IN ('noticed', 'submitted');
    IF NOT FOUND THEN
        RETURN false;
    END IF;
    IF p_state = 'paid' THEN
        UPDATE payment.auto_pay SET failures = 0 WHERE id = v_auto;
    ELSIF p_state = 'failed' AND p_reason NOT IN ('paused', 'cancelled') THEN
        UPDATE payment.auto_pay SET failures = failures + 1,
            state = CASE WHEN state = 'active'
                AND (failures + 1 >= p_pause_after OR p_reason = 'biller_stopped')
                THEN 'paused' ELSE state END
            WHERE id = v_auto;
    END IF;
    RETURN true;
END;
$$;
GRANT EXECUTE ON FUNCTION payment.close_run(uuid, text, text, int) TO payment_write;

-- Locks a noticed run for its sending, the set-up first: the order of `close_run`.
CREATE FUNCTION payment.lock_run(p_run uuid, p_attempt int) RETURNS boolean
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    v_auto uuid;
    v_state text;
BEGIN
    SELECT r.auto_id INTO v_auto FROM payment.auto_run r WHERE r.id = p_run;
    SELECT a.state INTO v_state FROM payment.auto_pay a WHERE a.id = v_auto FOR SHARE;
    PERFORM 1 FROM payment.auto_run r WHERE r.id = p_run AND r.state = 'noticed'
        AND r.attempt = p_attempt FOR NO KEY UPDATE;
    RETURN FOUND AND v_state = 'active';
END;
$$;
GRANT EXECUTE ON FUNCTION payment.lock_run(uuid, int) TO payment_write;
