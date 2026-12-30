-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
-- Clearing, debts and stand-in (CRD-045 to CRD-050).

ALTER TABLE cards.authorisation
    ADD COLUMN stand_in boolean NOT NULL DEFAULT false,
    ADD COLUMN cleared_minor bigint NOT NULL DEFAULT 0 CHECK (cleared_minor >= 0),
    ADD COLUMN prebooked_minor bigint NOT NULL DEFAULT 0 CHECK (prebooked_minor >= 0),
    ADD COLUMN merchant_ref text CHECK (char_length(merchant_ref) <= 64),
    ADD COLUMN merchant_label text CHECK (char_length(merchant_label) <= 200);
CREATE INDEX authorisation_stand_in ON cards.authorisation (decided_ms, id)
    WHERE state = 'deciding' AND stand_in;
DROP INDEX cards.authorisation_single_use;
CREATE UNIQUE INDEX authorisation_single_use ON cards.authorisation (card_id)
    WHERE single_use AND state <> 'refused' AND NOT stand_in;

-- A debt is what was owed and could not be taken (CRD-047).
CREATE TABLE cards.debt (
    id uuid PRIMARY KEY,
    card_id text NOT NULL REFERENCES cards.card (id),
    holder text NOT NULL CHECK (holder ~ '^pty_[0-9a-z]{26}$'),
    authorisation_id uuid REFERENCES cards.authorisation (id),
    -- The key of the booking that fell short: one debt for each.
    source_ref text NOT NULL UNIQUE CHECK (char_length(source_ref) BETWEEN 1 AND 200),
    funding_ref text NOT NULL,
    currency text NOT NULL CHECK (currency ~ '^[A-Z]{3}$'),
    amount_minor bigint NOT NULL CHECK (amount_minor > 0),
    remaining_minor bigint NOT NULL CHECK (remaining_minor BETWEEN 0 AND amount_minor),
    state text NOT NULL CHECK (state IN ('open', 'repaid', 'written_off')),
    created_ms bigint NOT NULL,
    cause_id uuid NOT NULL,
    CHECK ((state = 'repaid') = (remaining_minor = 0))
);
SELECT kit.keep('cards.debt', 'state');
CREATE INDEX debt_open ON cards.debt (funding_ref, created_ms, id) WHERE state = 'open';
CREATE INDEX debt_holder ON cards.debt (holder) WHERE state = 'open';
CREATE INDEX debt_card ON cards.debt (card_id);

-- What is left of a debt changes only through a recovery.
CREATE FUNCTION cards.guard_debt() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF TG_OP = 'INSERT' THEN
        IF NEW.state <> 'open' OR NEW.remaining_minor <> NEW.amount_minor THEN
            RAISE EXCEPTION 'a debt begins open and whole' USING ERRCODE = 'WC003';
        END IF;
    ELSIF (NEW.id, NEW.card_id, NEW.holder, NEW.source_ref, NEW.funding_ref, NEW.currency,
        NEW.amount_minor, NEW.created_ms) IS DISTINCT FROM (OLD.id, OLD.card_id, OLD.holder,
        OLD.source_ref, OLD.funding_ref, OLD.currency, OLD.amount_minor, OLD.created_ms)
        OR NEW.remaining_minor > OLD.remaining_minor OR NEW.state = 'written_off'
        OR (pg_trigger_depth() < 2
            AND (NEW.remaining_minor, NEW.state) IS DISTINCT FROM
                (OLD.remaining_minor, OLD.state)) THEN
        RAISE EXCEPTION 'a debt changes only by a recovery' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard_debt BEFORE INSERT OR UPDATE ON cards.debt
    FOR EACH ROW EXECUTE FUNCTION cards.guard_debt();
ALTER TABLE cards.debt ENABLE ALWAYS TRIGGER guard_debt;

-- One attempt at a time for each debt; its key is the debt and the number (CRD-048).
CREATE TABLE cards.recovery (
    debt_id uuid NOT NULL REFERENCES cards.debt (id),
    seq integer NOT NULL CHECK (seq > 0),
    asked_minor bigint NOT NULL CHECK (asked_minor > 0),
    taken_minor bigint CHECK (taken_minor BETWEEN 0 AND asked_minor),
    cause_id uuid NOT NULL,
    PRIMARY KEY (debt_id, seq)
);
SELECT kit.keep('cards.recovery', 'state');
CREATE UNIQUE INDEX recovery_open ON cards.recovery (debt_id) WHERE taken_minor IS NULL;

CREATE FUNCTION cards.guard_recovery() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    owed cards.debt;
BEGIN
    SELECT d.* INTO owed FROM cards.debt AS d WHERE d.id = NEW.debt_id FOR UPDATE;
    IF TG_OP = 'INSERT' THEN
        IF NEW.taken_minor IS NOT NULL OR owed.state <> 'open'
            OR NEW.asked_minor > owed.remaining_minor
            OR EXISTS (SELECT 1 FROM cards.debt AS o WHERE o.funding_ref = owed.funding_ref
                AND o.state = 'open' AND (o.created_ms, o.id) < (owed.created_ms, owed.id)) THEN
            RAISE EXCEPTION 'this debt is not recovered now' USING ERRCODE = 'WC003';
        END IF;
    ELSIF (NEW.debt_id, NEW.seq, NEW.asked_minor) IS DISTINCT FROM
        (OLD.debt_id, OLD.seq, OLD.asked_minor) OR OLD.taken_minor IS NOT NULL THEN
        RAISE EXCEPTION 'a recovery is counted once' USING ERRCODE = 'WC003';
    ELSIF NEW.taken_minor > 0 THEN
        UPDATE cards.debt SET remaining_minor = owed.remaining_minor - NEW.taken_minor,
            state = CASE WHEN owed.remaining_minor = NEW.taken_minor THEN 'repaid'
                ELSE 'open' END
        WHERE id = owed.id;
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard_recovery BEFORE INSERT OR UPDATE ON cards.recovery
    FOR EACH ROW EXECUTE FUNCTION cards.guard_recovery();
ALTER TABLE cards.recovery ENABLE ALWAYS TRIGGER guard_recovery;

-- One row for each clearing of the processor, so that each is booked once.
CREATE TABLE cards.clearing (
    connector text NOT NULL,
    clearing_ref text NOT NULL CHECK (char_length(clearing_ref) BETWEEN 1 AND 64),
    content bytea NOT NULL CHECK (octet_length(content) = 32),
    card_id text NOT NULL REFERENCES cards.card (id),
    authorisation_id uuid REFERENCES cards.authorisation (id),
    amount_minor bigint NOT NULL CHECK (amount_minor > 0),
    -- The part that the hold takes, and what of the hold is released after it.
    on_hold_minor bigint NOT NULL CHECK (on_hold_minor BETWEEN 0 AND amount_minor),
    release_minor bigint NOT NULL CHECK (release_minor >= 0),
    state text NOT NULL CHECK (state IN ('due', 'booked')),
    cause_id uuid NOT NULL,
    PRIMARY KEY (connector, clearing_ref)
);
SELECT kit.keep('cards.clearing', 'state');
CREATE INDEX clearing_due ON cards.clearing (connector, clearing_ref) WHERE state = 'due';

CREATE OR REPLACE FUNCTION cards.guard_authorisation() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    card cards.card;
    control cards.control;
    spent_day numeric;
    spent_month numeric;
BEGIN
    IF TG_OP = 'INSERT' THEN
        IF NEW.state = 'refused' THEN
            RETURN NEW;
        ELSIF NEW.state <> 'deciding' OR NEW.reversed_minor <> 0 OR NEW.cleared_minor <> 0
            OR NEW.prebooked_minor <> 0 THEN
            RAISE EXCEPTION 'an authorisation begins undecided' USING ERRCODE = 'WC003';
        END IF;
        SELECT c.* INTO card FROM cards.card AS c WHERE c.id = NEW.card_id FOR UPDATE;
        IF card.kind <> 'wallet' OR card.currency <> NEW.currency
            OR card.connector IS DISTINCT FROM NEW.connector
            OR NEW.single_use <> (card.form = 'single_use') THEN
            RAISE EXCEPTION 'this card takes no payment' USING ERRCODE = 'WC003';
        END IF;
        -- What the processor decided alone is owed whatever the card says now (CRD-050).
        IF NEW.stand_in THEN
            RETURN NEW;
        END IF;
        IF card.state <> 'active' OR EXISTS (SELECT 1 FROM cards.debt AS d
            WHERE d.holder = card.holder AND d.state = 'open') THEN
            RAISE EXCEPTION 'this card takes no payment' USING ERRCODE = 'WC003';
        END IF;
        SELECT c.* INTO control FROM cards.control AS c WHERE c.card_id = NEW.card_id;
        SELECT coalesce(sum(greatest(a.billing_minor - a.reversed_minor, a.cleared_minor))
                FILTER (WHERE a.day = NEW.day), 0),
            coalesce(sum(greatest(a.billing_minor - a.reversed_minor, a.cleared_minor)), 0)
        INTO spent_day, spent_month FROM cards.authorisation AS a
        WHERE a.card_id = NEW.card_id AND a.month = NEW.month AND a.state <> 'refused';
        IF NEW.billing_minor > control.limit_payment
            OR spent_day + NEW.billing_minor > control.limit_day
            OR spent_month + NEW.billing_minor > control.limit_month THEN
            RAISE EXCEPTION 'a limit of the card is passed' USING ERRCODE = 'WC003';
        END IF;
        RETURN NEW;
    END IF;
    IF (NEW.card_id, NEW.connector, NEW.processor_ref, NEW.billing_minor, NEW.currency,
        NEW.single_use) IS DISTINCT FROM (OLD.card_id, OLD.connector, OLD.processor_ref,
        OLD.billing_minor, OLD.currency, OLD.single_use)
        OR (NEW.request_hash, NEW.day, NEW.month, NEW.deadline_ms) IS DISTINCT FROM
            (OLD.request_hash, OLD.day, OLD.month, OLD.deadline_ms)
        OR NEW.reversed_minor < OLD.reversed_minor OR NEW.cleared_minor < OLD.cleared_minor
        OR (OLD.stand_in AND NOT NEW.stand_in)
        OR (NEW.prebooked_minor > OLD.prebooked_minor
            AND NOT (OLD.stand_in AND OLD.state = 'deciding')) THEN
        RAISE EXCEPTION 'this of an authorisation does not change' USING ERRCODE = 'WC003';
    END IF;
    IF NEW.state <> OLD.state AND (OLD.state, NEW.state) NOT IN (('deciding', 'held'),
        ('deciding', 'refused'), ('held', 'cleared'), ('held', 'reversed'), ('held', 'expired'),
        ('expired', 'cleared'))
        AND NOT (NEW.stand_in AND (OLD.state, NEW.state) IN (('deciding', 'cleared'),
            ('refused', 'deciding'))) THEN
        RAISE EXCEPTION 'an authorisation does not go from % to %', OLD.state, NEW.state
            USING ERRCODE = 'WC003';
    END IF;
    IF OLD.state = 'deciding' AND NEW.state = 'held' AND NOT NEW.stand_in THEN
        SELECT c.* INTO card FROM cards.card AS c WHERE c.id = NEW.card_id FOR SHARE;
        IF card.state <> 'active'
            OR NEW.deadline_ms < extract(epoch FROM clock_timestamp()) * 1000 THEN
            RAISE EXCEPTION 'too late to approve' USING ERRCODE = 'WC003';
        END IF;
    END IF;
    RETURN NEW;
END;
$$;

-- The stand-in limits of the processor follow the state of the card (CRD-049).
CREATE FUNCTION cards.stand_in_follows() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF NEW.state <> OLD.state AND NEW.kind = 'wallet' AND NEW.processor_ref IS NOT NULL
        AND NEW.state IN ('producing', 'active', 'frozen', 'blocked') THEN
        NEW.controls_unsent := true;
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER stand_in_follows BEFORE UPDATE ON cards.card
    FOR EACH ROW EXECUTE FUNCTION cards.stand_in_follows();
ALTER TABLE cards.card ENABLE ALWAYS TRIGGER stand_in_follows;
