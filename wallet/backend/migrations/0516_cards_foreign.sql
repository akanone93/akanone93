-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- What a payment in another currency cost (CRD-066), and a clearing that books nothing more.

-- A clearing whose amount a stand-in report has booked already is kept too: otherwise the same
-- report with another key would be booked as a new one.
ALTER TABLE cards.clearing
    DROP CONSTRAINT clearing_amount_minor_check,
    ADD CONSTRAINT clearing_amount_minor_check
        CHECK (amount_minor > 0 OR (amount_minor = 0 AND state = 'booked'));

CREATE TABLE cards.foreign_payment (
    connector text NOT NULL,
    clearing_ref text NOT NULL,
    card_id text NOT NULL REFERENCES cards.card (id),
    holder text NOT NULL CHECK (holder ~ '^pty_[0-9a-z]{26}$'),
    authorisation_id uuid REFERENCES cards.authorisation (id),
    amount_currency text NOT NULL CHECK (amount_currency ~ '^[A-Z]{3}$'),
    amount_minor bigint NOT NULL CHECK (amount_minor > 0),
    currency text NOT NULL CHECK (currency ~ '^[A-Z]{3}$' AND currency <> amount_currency),
    -- What the card pays, with the fee of the processor in it.
    billing_minor bigint NOT NULL CHECK (billing_minor > 0),
    fee_minor bigint NOT NULL CHECK (fee_minor >= 0 AND fee_minor < billing_minor),
    -- The rate of the processor, of the amounts themselves.
    rate text NOT NULL CHECK (rate ~ '^[0-9]{1,18}([.][0-9]{1,12})?$'),
    -- What the amount is worth at the mid rate of the institution. `unknown` stays unknown.
    reference text NOT NULL CHECK (reference IN ('due', 'known', 'unknown')),
    reference_rate text CHECK (reference_rate ~ '^[0-9]{1,18}([.][0-9]{1,12})?$'),
    reference_minor bigint CHECK (reference_minor >= 0),
    cleared_ms bigint NOT NULL,
    cause_id uuid NOT NULL,
    PRIMARY KEY (connector, clearing_ref),
    CHECK ((reference = 'known') = (reference_rate IS NOT NULL)),
    CHECK ((reference_rate IS NULL) = (reference_minor IS NULL))
);
SELECT kit.keep('cards.foreign_payment', 'state');
CREATE INDEX foreign_holder ON cards.foreign_payment (holder, cleared_ms DESC, clearing_ref DESC);
CREATE INDEX foreign_due ON cards.foreign_payment (cleared_ms, connector, clearing_ref)
    WHERE reference = 'due';

CREATE FUNCTION cards.guard_foreign() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF TG_OP = 'INSERT' THEN
        IF NEW.reference <> 'due' THEN
            RAISE EXCEPTION 'nobody has compared this payment yet' USING ERRCODE = 'WC003';
        END IF;
    ELSIF OLD.reference <> 'due'
        OR (NEW.connector, NEW.clearing_ref, NEW.card_id, NEW.holder, NEW.authorisation_id,
            NEW.amount_currency, NEW.amount_minor, NEW.currency, NEW.billing_minor,
            NEW.fee_minor, NEW.rate, NEW.cleared_ms)
        IS DISTINCT FROM (OLD.connector, OLD.clearing_ref, OLD.card_id, OLD.holder,
            OLD.authorisation_id, OLD.amount_currency, OLD.amount_minor, OLD.currency,
            OLD.billing_minor, OLD.fee_minor, OLD.rate, OLD.cleared_ms) THEN
        RAISE EXCEPTION 'what a payment cost is written once' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard_foreign BEFORE INSERT OR UPDATE ON cards.foreign_payment
    FOR EACH ROW EXECUTE FUNCTION cards.guard_foreign();
ALTER TABLE cards.foreign_payment ENABLE ALWAYS TRIGGER guard_foreign;
