-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- Payments to billers (§2.4, §2.5) and what keeps a bill from being paid twice. This module
-- books nothing: a row follows the movement that carries the money.

CREATE TABLE payment.purchase (
    cause_id uuid NOT NULL,
    id uuid PRIMARY KEY,
    party_id text NOT NULL CHECK (party_id ~ '^pty_[0-9a-z]{26}$'),
    kind text NOT NULL CHECK (kind IN ('bill', 'prepaid', 'airtime', 'data')),
    biller_id text NOT NULL REFERENCES payment.biller (id),
    product_id text REFERENCES payment.product (id),
    lookup_id uuid REFERENCES payment.bill_lookup (id),
    returns_token boolean NOT NULL,
    returns_receipt boolean NOT NULL,
    target_ref text NOT NULL CHECK (target_ref ~ '^xac_[0-9a-z]{26}$'),
    target_hash bytea NOT NULL CHECK (octet_length(target_hash) = 32),
    target_masked text NOT NULL
        CHECK (target_masked !~ '[0-9]{5}' AND target_masked LIKE '%•%'),
    bill_key bytea NOT NULL CHECK (octet_length(bill_key) = 32),
    -- Whether the biller numbers its bills; without numbers only the same party is held back.
    numbered boolean NOT NULL,
    partial boolean NOT NULL,
    amount bigint NOT NULL CHECK (amount > 0),
    currency text NOT NULL CHECK (currency ~ '^[A-Z]{3}$'),
    quote_id text NOT NULL UNIQUE CHECK (quote_id ~ '^qte_[0-9a-z]{26}$'),
    quote_expires_at timestamptz NOT NULL,
    movement_id text UNIQUE CHECK (movement_id ~ '^mov_[0-9a-z]{26}$'),
    state text NOT NULL DEFAULT 'prepared'
        CHECK (state IN ('prepared', 'submitted', 'succeeded', 'failed', 'abandoned')),
    end_cause text CHECK (end_cause IN ('refused', 'failed', 'cancelled', 'expired')),
    biller_ref text CHECK (char_length(biller_ref) BETWEEN 1 AND 500),
    official_receipt_no text CHECK (char_length(official_receipt_no) BETWEEN 1 AND 500),
    next_ask_at timestamptz,
    asks integer NOT NULL DEFAULT 0 CHECK (asks >= 0),
    created_at timestamptz NOT NULL DEFAULT transaction_timestamp(),
    submitted_at timestamptz,
    paid_at timestamptz,
    ended_at timestamptz,
    settled_at timestamptz NOT NULL DEFAULT transaction_timestamp(),
    CHECK (state NOT IN ('submitted', 'succeeded', 'failed') OR movement_id IS NOT NULL),
    CHECK (state NOT IN ('prepared', 'abandoned') OR movement_id IS NULL),
    CHECK ((state = 'succeeded') = (paid_at IS NOT NULL)),
    CHECK ((state = 'failed') = (end_cause IS NOT NULL)),
    CHECK (state = 'succeeded' OR (biller_ref IS NULL AND official_receipt_no IS NULL)),
    CHECK ((kind IN ('bill', 'prepaid')) = (lookup_id IS NOT NULL))
);
SELECT kit.keep('payment.purchase', 'state');
CREATE INDEX purchase_bill ON payment.purchase (bill_key)
    WHERE state IN ('prepared', 'submitted', 'succeeded');
-- A check that led to a payment is not used again while that payment stands.
CREATE UNIQUE INDEX purchase_lookup ON payment.purchase (lookup_id)
    WHERE state IN ('prepared', 'submitted', 'succeeded');
CREATE INDEX purchase_party ON payment.purchase (party_id, created_at, id);
CREATE INDEX purchase_open ON payment.purchase (settled_at)
    WHERE state IN ('prepared', 'submitted');
CREATE INDEX purchase_ask ON payment.purchase (next_ask_at) WHERE next_ask_at IS NOT NULL;
CREATE INDEX purchase_measure ON payment.purchase (ended_at, biller_id) WHERE ended_at IS NOT NULL;
CREATE INDEX purchase_product ON payment.purchase (product_id);

-- Whether a bill may be prepared. Those who ask for one bill wait for each other, so two at
-- once cannot both be told that it is free (PMT-022).
CREATE FUNCTION payment.bill_state(p_key bytea, p_party text, p_numbered boolean,
    p_partial boolean, p_lookup uuid) RETURNS text
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    PERFORM pg_advisory_xact_lock(7387, hashtext(encode(p_key, 'hex')));
    IF EXISTS (SELECT 1 FROM payment.purchase p WHERE p.bill_key = p_key
        AND p.state IN ('prepared', 'submitted') AND (p_numbered OR p.party_id = p_party)) THEN
        RETURN 'busy';
    END IF;
    IF p_numbered AND NOT p_partial AND EXISTS (SELECT 1 FROM payment.purchase p
        WHERE p.bill_key = p_key AND p.state = 'succeeded') THEN
        RETURN 'paid';
    END IF;
    IF p_lookup IS NOT NULL AND EXISTS (SELECT 1 FROM payment.purchase p
        WHERE p.lookup_id = p_lookup AND p.state IN ('prepared', 'submitted', 'succeeded')) THEN
        RETURN 'used';
    END IF;
    RETURN 'free';
END;
$$;
GRANT EXECUTE ON FUNCTION payment.bill_state(bytea, text, boolean, boolean, uuid)
    TO payment_write;

-- What a new payment has to keep, whoever writes it.
CREATE FUNCTION payment.admit_purchase() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    b payment.biller;
    l payment.bill_lookup;
BEGIN
    IF NEW.state <> 'prepared' OR NEW.movement_id IS NOT NULL THEN
        RAISE EXCEPTION 'a purchase begins prepared' USING ERRCODE = 'WC003';
    END IF;
    NEW.created_at := transaction_timestamp();
    NEW.settled_at := transaction_timestamp();
    IF NEW.quote_expires_at <= transaction_timestamp() THEN
        RAISE EXCEPTION 'the quote has ended' USING ERRCODE = 'WC003';
    END IF;
    IF payment.bill_state(NEW.bill_key, NEW.party_id, NEW.numbered, NEW.partial,
        NEW.lookup_id) <> 'free' THEN
        RAISE EXCEPTION 'the bill is not free' USING ERRCODE = 'WC003';
    END IF;
    SELECT x.* INTO b FROM payment.biller x WHERE x.id = NEW.biller_id;
    IF b.state = 'stopped' OR b.kind <> NEW.kind OR b.currency <> NEW.currency
        OR b.returns_token <> NEW.returns_token OR NEW.amount < coalesce(b.minimum, 1)
        OR NEW.amount > coalesce(b.maximum, NEW.amount) THEN
        RAISE EXCEPTION 'the biller does not take this payment' USING ERRCODE = 'WC003';
    END IF;
    IF NEW.lookup_id IS NOT NULL THEN
        SELECT x.* INTO l FROM payment.bill_lookup x WHERE x.id = NEW.lookup_id;
        IF l.party_id <> NEW.party_id OR l.biller_id <> NEW.biller_id
            OR l.expires_at <= transaction_timestamp() OR l.reference_hash <> NEW.target_hash
            OR l.currency <> NEW.currency
            OR (NOT b.partial_allowed AND NEW.amount < l.amount_due)
            OR (NOT b.overpay_allowed AND NEW.amount > l.amount_due) THEN
            RAISE EXCEPTION 'the check does not cover this payment' USING ERRCODE = 'WC003';
        END IF;
    END IF;
    IF NEW.product_id IS NOT NULL AND NOT EXISTS (SELECT 1 FROM payment.product p
        WHERE p.id = NEW.product_id AND p.biller_id = NEW.biller_id AND p.state = 'offered'
        AND p.price = NEW.amount AND p.currency = NEW.currency) THEN
        RAISE EXCEPTION 'the product is not offered at this price' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER admit BEFORE INSERT ON payment.purchase
    FOR EACH ROW EXECUTE FUNCTION payment.admit_purchase();

-- §3.2, and nothing else. What was asked for never changes.
CREATE FUNCTION payment.guard_purchase() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF ROW(NEW.id, NEW.party_id, NEW.kind, NEW.biller_id, NEW.product_id, NEW.lookup_id,
        NEW.returns_token, NEW.returns_receipt, NEW.target_ref, NEW.target_hash,
        NEW.target_masked, NEW.bill_key, NEW.numbered, NEW.partial, NEW.amount, NEW.currency,
        NEW.quote_id, NEW.quote_expires_at, NEW.created_at) IS DISTINCT FROM
        ROW(OLD.id, OLD.party_id, OLD.kind, OLD.biller_id, OLD.product_id, OLD.lookup_id,
        OLD.returns_token, OLD.returns_receipt, OLD.target_ref, OLD.target_hash,
        OLD.target_masked, OLD.bill_key, OLD.numbered, OLD.partial, OLD.amount, OLD.currency,
        OLD.quote_id, OLD.quote_expires_at, OLD.created_at) THEN
        RAISE EXCEPTION 'what was asked for stays' USING ERRCODE = 'WC003';
    END IF;
    IF (OLD.movement_id IS NOT NULL AND NEW.movement_id IS DISTINCT FROM OLD.movement_id)
        OR (OLD.biller_ref IS NOT NULL AND NEW.biller_ref IS DISTINCT FROM OLD.biller_ref)
        OR (OLD.official_receipt_no IS NOT NULL
            AND NEW.official_receipt_no IS DISTINCT FROM OLD.official_receipt_no) THEN
        RAISE EXCEPTION 'a reference is set once' USING ERRCODE = 'WC003';
    END IF;
    IF NEW.state <> OLD.state AND (OLD.state, NEW.state) NOT IN (('prepared', 'submitted'),
        ('prepared', 'abandoned'), ('submitted', 'succeeded'), ('submitted', 'failed')) THEN
        RAISE EXCEPTION 'the purchase cannot take this state' USING ERRCODE = 'WC003';
    END IF;
    IF NEW.state = 'abandoned' AND OLD.state <> 'abandoned'
        AND OLD.quote_expires_at > transaction_timestamp() THEN
        RAISE EXCEPTION 'the quote has not ended' USING ERRCODE = 'WC003';
    END IF;
    IF NEW.state = OLD.state AND (NEW.paid_at, NEW.ended_at, NEW.end_cause)
        IS DISTINCT FROM (OLD.paid_at, OLD.ended_at, OLD.end_cause) THEN
        RAISE EXCEPTION 'an outcome stays' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard BEFORE UPDATE ON payment.purchase
    FOR EACH ROW EXECUTE FUNCTION payment.guard_purchase();

-- The token of a prepaid purchase (§2.5): sealed under the key of the module, never readable
-- here, and written once.
CREATE TABLE payment.token (
    cause_id uuid NOT NULL,
    purchase_id uuid PRIMARY KEY REFERENCES payment.purchase (id),
    state text NOT NULL DEFAULT 'awaited' CHECK (state IN ('awaited', 'ready', 'missing')),
    sealed bytea CHECK (octet_length(sealed) BETWEEN 29 AND 2048),
    units text CHECK (units ~ '^[0-9]{1,19}(\.[0-9]{1,12})?$'),
    unit text,
    deductions text CHECK (char_length(deductions) <= 4096),
    ready_at timestamptz,
    delete_after timestamptz,
    sent boolean NOT NULL DEFAULT false,
    CHECK ((state = 'ready') = (ready_at IS NOT NULL)),
    CHECK ((state = 'ready') = (delete_after IS NOT NULL)),
    CHECK (sealed IS NULL OR state = 'ready')
);
SELECT kit.keep('payment.token', 'state');
CREATE INDEX token_unsent ON payment.token (ready_at) WHERE state = 'ready' AND NOT sent;
CREATE INDEX token_old ON payment.token (delete_after) WHERE sealed IS NOT NULL;
CREATE INDEX token_missing ON payment.token (purchase_id) WHERE state = 'missing';

CREATE FUNCTION payment.guard_token() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF TG_OP = 'INSERT' THEN
        IF NEW.state <> 'awaited' OR NEW.sent OR NOT EXISTS (SELECT 1 FROM payment.purchase p
            WHERE p.id = NEW.purchase_id AND p.state = 'succeeded' AND p.returns_token) THEN
            RAISE EXCEPTION 'a token is awaited after a payment' USING ERRCODE = 'WC003';
        END IF;
        RETURN NEW;
    END IF;
    IF NEW.purchase_id <> OLD.purchase_id OR (NEW.state <> OLD.state AND (OLD.state, NEW.state)
        NOT IN (('awaited', 'ready'), ('awaited', 'missing'), ('missing', 'ready'))) THEN
        RAISE EXCEPTION 'the token cannot take this state' USING ERRCODE = 'WC003';
    END IF;
    IF OLD.state = 'ready' THEN
        IF ROW(NEW.units, NEW.unit, NEW.deductions, NEW.ready_at, NEW.delete_after)
            IS DISTINCT FROM
            ROW(OLD.units, OLD.unit, OLD.deductions, OLD.ready_at, OLD.delete_after)
            OR (NEW.sealed IS DISTINCT FROM OLD.sealed
                AND (NEW.sealed IS NOT NULL OR OLD.delete_after > transaction_timestamp())) THEN
            RAISE EXCEPTION 'a token stays until its time' USING ERRCODE = 'WC003';
        END IF;
    ELSIF NEW.state = 'ready' AND NEW.sealed IS NULL THEN
        RAISE EXCEPTION 'a ready token is there' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard BEFORE INSERT OR UPDATE ON payment.token
    FOR EACH ROW EXECUTE FUNCTION payment.guard_token();
