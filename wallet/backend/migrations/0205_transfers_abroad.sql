-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- Transfers abroad (TRF-030 to TRF-036). movement books; here stands what was asked for, what
-- the partner has reported and whether the sender asked to cancel. No pick-up code is kept.

CREATE TABLE transfer.remit_quote (
    cause_id uuid NOT NULL,
    quote_id text PRIMARY KEY REFERENCES transfer.prepared (quote_id),
    country text NOT NULL CHECK (country ~ '^[A-Z]{2}$'),
    method text NOT NULL CHECK (method IN ('account', 'wallet', 'cash_pickup')),
    receiver_ref text NOT NULL CHECK (receiver_ref ~ '^xac_[0-9a-z]{26}$'),
    purpose_code text NOT NULL,
    relation_code text NOT NULL,
    source_of_funds_code text NOT NULL,
    return_rate_rule text NOT NULL CHECK (return_rate_rule IN ('original', 'current')),
    received bigint NOT NULL CHECK (received > 0),
    received_currency text NOT NULL CHECK (received_currency ~ '^[A-Z]{3}$')
);
SELECT kit.keep('transfer.remit_quote', 'history');

CREATE TABLE transfer.remittance (
    cause_id uuid NOT NULL,
    movement_id text PRIMARY KEY CHECK (movement_id ~ '^mov_[0-9a-z]{26}$'),
    quote_id text NOT NULL UNIQUE REFERENCES transfer.movement_link (quote_id),
    party_id text NOT NULL,
    partner_ref text NOT NULL CHECK (partner_ref ~ '^[A-Za-z0-9_-]{1,64}$'),
    state text NOT NULL DEFAULT 'sent'
        CHECK (state IN ('sent', 'ready', 'paid_out', 'cancel_requested', 'returned'))
);
SELECT kit.keep('transfer.remittance', 'state');
CREATE INDEX remittance_open ON transfer.remittance (party_id)
    WHERE state NOT IN ('paid_out', 'returned');

-- §3.5 and nothing else: paid out and returned are final, so money goes back once.
CREATE FUNCTION transfer.guard_remittance() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF TG_OP = 'INSERT' THEN
        IF NEW.state <> 'sent' OR NOT EXISTS (SELECT 1 FROM transfer.movement_link l
            JOIN transfer.remit_quote q ON q.quote_id = l.quote_id
            JOIN transfer.prepared p ON p.quote_id = l.quote_id
            WHERE l.quote_id = NEW.quote_id AND l.movement_id = NEW.movement_id
                AND p.party_id = NEW.party_id AND p.movement_type = 'remit_out') THEN
            RAISE EXCEPTION 'not a transfer abroad of this party' USING ERRCODE = 'WC003';
        END IF;
        RETURN NEW;
    END IF;
    IF (NEW.movement_id, NEW.quote_id, NEW.party_id, NEW.partner_ref)
        IS DISTINCT FROM (OLD.movement_id, OLD.quote_id, OLD.party_id, OLD.partner_ref)
        OR (NEW.state <> OLD.state AND (OLD.state, NEW.state) NOT IN (('sent', 'ready'),
            ('sent', 'paid_out'), ('ready', 'paid_out'), ('sent', 'cancel_requested'),
            ('ready', 'cancel_requested'), ('cancel_requested', 'returned'),
            ('cancel_requested', 'paid_out'), ('sent', 'returned'), ('ready', 'returned'))) THEN
        RAISE EXCEPTION 'not a step of a transfer abroad' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard BEFORE INSERT OR UPDATE ON transfer.remittance
    FOR EACH ROW EXECUTE FUNCTION transfer.guard_remittance();

-- A report of the partner. 'refused': another amount or order than was sent; 'final': it
-- contradicts an end that stands; reports arrive twice and out of order.
CREATE FUNCTION transfer.remit_report(p_movement text, p_partner text, p_amount bigint,
    p_currency text, p_state text) RETURNS text
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    q record;
    r transfer.remittance;
BEGIN
    PERFORM pg_advisory_xact_lock(7525, hashtext(p_movement));
    SELECT l.quote_id, p.party_id, x.received, x.received_currency INTO q
    FROM transfer.movement_link l
    JOIN transfer.remit_quote x ON x.quote_id = l.quote_id
    JOIN transfer.prepared p ON p.quote_id = l.quote_id
    WHERE l.movement_id = p_movement;
    IF NOT FOUND THEN
        RETURN 'unknown';
    END IF;
    IF p_amount IS NOT NULL
        AND (p_amount <> q.received OR p_currency IS DISTINCT FROM q.received_currency) THEN
        RETURN 'refused';
    END IF;
    SELECT * INTO r FROM transfer.remittance WHERE movement_id = p_movement FOR UPDATE;
    IF NOT FOUND THEN
        IF p_partner IS NULL OR p_amount IS NULL THEN
            RETURN 'unknown';
        END IF;
        INSERT INTO transfer.remittance (movement_id, quote_id, party_id, partner_ref)
        VALUES (p_movement, q.quote_id, q.party_id, p_partner)
        RETURNING * INTO r;
    END IF;
    IF p_partner IS NOT NULL AND r.partner_ref <> p_partner THEN
        RETURN 'refused';
    END IF;
    IF p_state IN ('sent', r.state) OR (p_state = 'ready' AND r.state <> 'sent') THEN
        RETURN 'same';
    END IF;
    IF r.state IN ('paid_out', 'returned') THEN
        RETURN 'final';
    END IF;
    UPDATE transfer.remittance SET state = p_state WHERE movement_id = p_movement;
    RETURN 'changed';
END;
$$;

-- The sender or staff (p_party null) ask to cancel: 'ask' the partner, or how it stands.
CREATE FUNCTION transfer.remit_cancel(p_movement text, p_party text) RETURNS text
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    r transfer.remittance;
BEGIN
    SELECT * INTO r FROM transfer.remittance WHERE movement_id = p_movement
        AND (p_party IS NULL OR party_id = p_party) FOR UPDATE;
    IF NOT FOUND THEN
        RETURN 'none';
    END IF;
    IF r.state IN ('paid_out', 'returned') THEN
        RETURN r.state;
    END IF;
    IF r.state <> 'cancel_requested' THEN
        UPDATE transfer.remittance SET state = 'cancel_requested'
        WHERE movement_id = p_movement;
    END IF;
    RETURN 'ask';
END;
$$;

REVOKE EXECUTE ON FUNCTION transfer.remit_report(text, text, bigint, text, text),
    transfer.remit_cancel(text, text) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION transfer.remit_report(text, text, bigint, text, text),
    transfer.remit_cancel(text, text) TO transfer_write;
