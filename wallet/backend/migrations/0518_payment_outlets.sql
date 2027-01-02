-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- At an outlet the float pays (AGT-081): the payment belongs to the agent, and the check of the
-- bill to the person who serves there. That person is named, so that a check still covers only the
-- payment of whoever made it. Without a name the payer has asked.

ALTER TABLE payment.purchase ADD COLUMN asked_by text
    CHECK (asked_by IS NULL OR (asked_by ~ '^pty_[0-9a-z]{26}$' AND kind <> 'merchant'));

CREATE OR REPLACE FUNCTION payment.admit_purchase() RETURNS trigger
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
        IF l.party_id <> coalesce(NEW.asked_by, NEW.party_id) OR l.biller_id <> NEW.biller_id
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

CREATE OR REPLACE FUNCTION payment.guard_purchase() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF ROW(NEW.id, NEW.party_id, NEW.kind, NEW.biller_id, NEW.product_id, NEW.lookup_id,
        NEW.returns_token, NEW.returns_receipt, NEW.target_ref, NEW.target_hash,
        NEW.target_masked, NEW.bill_key, NEW.numbered, NEW.partial, NEW.amount, NEW.currency,
        NEW.quote_id, NEW.quote_expires_at, NEW.created_at, NEW.asked_by) IS DISTINCT FROM
        ROW(OLD.id, OLD.party_id, OLD.kind, OLD.biller_id, OLD.product_id, OLD.lookup_id,
        OLD.returns_token, OLD.returns_receipt, OLD.target_ref, OLD.target_hash,
        OLD.target_masked, OLD.bill_key, OLD.numbered, OLD.partial, OLD.amount, OLD.currency,
        OLD.quote_id, OLD.quote_expires_at, OLD.created_at, OLD.asked_by) THEN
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
