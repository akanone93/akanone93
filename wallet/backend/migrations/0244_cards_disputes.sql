-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
-- Disputes and top-ups by an outside card (CRD-070 to CRD-076).

CREATE TABLE cards.dispute (
    id uuid PRIMARY KEY,
    card_id text NOT NULL REFERENCES cards.card (id),
    connector text NOT NULL,
    movement_id text NOT NULL,
    amount_minor bigint NOT NULL CHECK (amount_minor > 0),
    currency text NOT NULL CHECK (currency ~ '^[A-Z]{3}$'),
    reason text NOT NULL CHECK (char_length(reason) BETWEEN 1 AND 40),
    answers jsonb NOT NULL CHECK (jsonb_array_length(answers) <= 6),
    evidence jsonb NOT NULL CHECK (jsonb_array_length(evidence) <= 10),
    dispute_ref text CHECK (char_length(dispute_ref) BETWEEN 1 AND 64),
    state text NOT NULL CHECK (state IN ('raised', 'with_processor', 'evidence_needed', 'won',
        'lost', 'withdrawn')),
    position bigint NOT NULL CHECK (position >= 0),
    raised_ms bigint NOT NULL,
    deadline_ms bigint,
    ended_ms bigint,
    reminded boolean NOT NULL,
    unsent boolean NOT NULL,
    credit text NOT NULL CHECK (credit IN ('none', 'due', 'given')),
    credit_movement text,
    back text NOT NULL CHECK (back IN ('none', 'done')),
    chargeback text NOT NULL CHECK (chargeback IN ('none', 'done')),
    cause_id uuid NOT NULL,
    UNIQUE (connector, dispute_ref),
    CHECK (back = 'none' OR chargeback = 'none')
);
SELECT kit.keep('cards.dispute', 'state');
CREATE UNIQUE INDEX dispute_open ON cards.dispute (movement_id)
    WHERE state IN ('raised', 'with_processor', 'evidence_needed');
CREATE UNIQUE INDEX dispute_won ON cards.dispute (movement_id) WHERE state = 'won';
CREATE INDEX dispute_movement ON cards.dispute (card_id, movement_id);
CREATE INDEX dispute_work ON cards.dispute (id)
    WHERE state IN ('raised', 'with_processor', 'evidence_needed') OR unsent
        OR (state = 'won' AND chargeback = 'none') OR (credit <> 'none' AND back = 'none');

-- The states of §3.4; money is given or taken back once, and only in the state for it.
CREATE FUNCTION cards.guard_dispute() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF TG_OP = 'INSERT' THEN
        IF NEW.state <> 'raised' OR NEW.credit <> 'none' OR NEW.back <> 'none'
            OR NEW.chargeback <> 'none' THEN
            RAISE EXCEPTION 'a dispute begins raised' USING ERRCODE = 'WC003';
        END IF;
        RETURN NEW;
    END IF;
    IF (NEW.id, NEW.card_id, NEW.connector, NEW.movement_id, NEW.amount_minor, NEW.currency)
        IS DISTINCT FROM (OLD.id, OLD.card_id, OLD.connector, OLD.movement_id,
        OLD.amount_minor, OLD.currency)
        OR (NEW.state <> OLD.state AND (OLD.state, NEW.state) NOT IN (
            ('raised', 'with_processor'), ('raised', 'withdrawn'),
            ('with_processor', 'withdrawn'), ('with_processor', 'evidence_needed'),
            ('evidence_needed', 'with_processor'), ('with_processor', 'won'),
            ('with_processor', 'lost'), ('evidence_needed', 'lost')))
        OR (NEW.credit <> OLD.credit AND NOT (
            (OLD.credit = 'none' AND NEW.credit = 'due'
                AND NEW.state IN ('raised', 'with_processor', 'evidence_needed'))
            OR (OLD.credit = 'due' AND NEW.credit = 'given')))
        OR (NEW.back <> OLD.back AND NOT (OLD.back = 'none' AND NEW.credit = 'given'
            AND NEW.state IN ('lost', 'withdrawn')))
        OR (NEW.chargeback <> OLD.chargeback AND NOT (OLD.chargeback = 'none'
            AND NEW.state = 'won' AND NEW.credit <> 'due')) THEN
        RAISE EXCEPTION 'a dispute does not change so' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard_dispute BEFORE INSERT OR UPDATE ON cards.dispute
    FOR EACH ROW EXECUTE FUNCTION cards.guard_dispute();
ALTER TABLE cards.dispute ENABLE ALWAYS TRIGGER guard_dispute;

CREATE TABLE cards.topup (
    id uuid PRIMARY KEY,
    holder text NOT NULL CHECK (holder ~ '^pty_[0-9a-z]{26}$'),
    wallet text NOT NULL,
    currency text NOT NULL CHECK (currency ~ '^[A-Z]{3}$'),
    amount_minor bigint NOT NULL CHECK (amount_minor > 0),
    fee_minor bigint NOT NULL CHECK (fee_minor >= 0),
    -- The reference of the outside card at the processor; never a number.
    outside_card text CHECK (char_length(outside_card) BETWEEN 1 AND 64
        AND outside_card !~ '[0-9]{13}'),
    state text NOT NULL CHECK (state IN ('prepared', 'taking', 'credited', 'failed')),
    taken_ms bigint,
    cause_id uuid NOT NULL,
    CHECK (state NOT IN ('taking', 'credited') OR outside_card IS NOT NULL)
);
SELECT kit.keep('cards.topup', 'state');
CREATE INDEX topup_holder ON cards.topup (holder, taken_ms) WHERE state IN ('taking', 'credited');
CREATE INDEX topup_open ON cards.topup (id) WHERE state = 'taking';

CREATE FUNCTION cards.guard_topup() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF TG_OP = 'INSERT' THEN
        IF NEW.state <> 'prepared' THEN
            RAISE EXCEPTION 'a top-up begins prepared' USING ERRCODE = 'WC003';
        END IF;
    ELSIF (NEW.id, NEW.holder, NEW.wallet, NEW.currency, NEW.amount_minor, NEW.fee_minor)
        IS DISTINCT FROM (OLD.id, OLD.holder, OLD.wallet, OLD.currency, OLD.amount_minor,
        OLD.fee_minor)
        OR (NEW.state <> OLD.state AND (OLD.state, NEW.state) NOT IN (('prepared', 'taking'),
            ('prepared', 'failed'), ('taking', 'credited'), ('taking', 'failed'))) THEN
        RAISE EXCEPTION 'a top-up does not change so' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard_topup BEFORE INSERT OR UPDATE ON cards.topup
    FOR EACH ROW EXECUTE FUNCTION cards.guard_topup();
ALTER TABLE cards.topup ENABLE ALWAYS TRIGGER guard_topup;
