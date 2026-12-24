-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- Commission lines, what is taken back, debts and the sums of a pair. The lines add up to the
-- total, a return takes no more than was given, and a debt is paid from the next commission.

CREATE TABLE pricing.commissions (
    movement_id uuid PRIMARY KEY,
    movement_type text NOT NULL CHECK (length(movement_type) BETWEEN 1 AND 64),
    plan_code text NOT NULL CHECK (length(plan_code) BETWEEN 1 AND 64),
    plan_version bigint NOT NULL CHECK (plan_version >= 0),
    rule text NOT NULL CHECK (length(rule) BETWEEN 1 AND 64),
    currency text NOT NULL CHECK (currency ~ '^[A-Z]{3}$' AND currency <> 'XXX'),
    amount bigint NOT NULL CHECK (amount > 0),
    charges bigint NOT NULL CHECK (charges >= 0),
    total bigint NOT NULL CHECK (total >= 0),
    clawback text NOT NULL CHECK (clawback IN ('full', 'proportion', 'none')),
    -- Set if earlier movements of the pair counted together with this one.
    pair text CHECK (length(pair) BETWEEN 1 AND 140),
    pair_end timestamptz,
    cause_id uuid NOT NULL,
    CHECK ((pair IS NULL) = (pair_end IS NULL))
);
SELECT kit.keep('pricing.commissions', 'history');

CREATE TABLE pricing.debts (
    party text NOT NULL CHECK (length(party) BETWEEN 1 AND 64),
    currency text NOT NULL CHECK (currency ~ '^[A-Z]{3}$'),
    owed bigint NOT NULL DEFAULT 0 CONSTRAINT debts_owed CHECK (owed >= 0),
    cause_id uuid NOT NULL,
    PRIMARY KEY (party, currency)
);
SELECT kit.keep('pricing.debts', 'state');

CREATE TABLE pricing.pair_sums (
    pair text NOT NULL CHECK (length(pair) BETWEEN 1 AND 140),
    movement_type text NOT NULL,
    currency text NOT NULL CHECK (currency ~ '^[A-Z]{3}$'),
    period_end timestamptz NOT NULL,
    amount bigint NOT NULL DEFAULT 0 CHECK (amount >= 0),
    charges bigint NOT NULL DEFAULT 0 CHECK (charges >= 0),
    commission bigint NOT NULL DEFAULT 0 CHECK (commission >= 0),
    cause_id uuid NOT NULL,
    PRIMARY KEY (pair, movement_type, currency, period_end)
);
SELECT kit.keep('pricing.pair_sums', 'state');

CREATE TABLE pricing.commission_lines (
    movement_id uuid NOT NULL REFERENCES pricing.commissions,
    receiver text NOT NULL
        CHECK (receiver IN ('agent', 'assistant', 'super_agent', 'partner')),
    party text NOT NULL CHECK (length(party) BETWEEN 1 AND 64),
    gross bigint NOT NULL CHECK (gross > 0),
    net bigint NOT NULL CHECK (net >= 0),
    paid_to_debt bigint NOT NULL CHECK (paid_to_debt >= 0),
    cause_id uuid NOT NULL,
    PRIMARY KEY (movement_id, receiver),
    CHECK (net <= gross AND paid_to_debt <= net)
);
SELECT kit.keep('pricing.commission_lines', 'history');
CREATE TABLE pricing.commission_taxes (
    movement_id uuid NOT NULL,
    receiver text NOT NULL,
    code text NOT NULL,
    account text NOT NULL,
    amount bigint NOT NULL CHECK (amount > 0),
    cause_id uuid NOT NULL,
    PRIMARY KEY (movement_id, receiver, code),
    FOREIGN KEY (movement_id, receiver) REFERENCES pricing.commission_lines
);
SELECT kit.keep('pricing.commission_taxes', 'history');

CREATE TABLE pricing.returns (
    return_id uuid PRIMARY KEY,
    movement_id uuid NOT NULL REFERENCES pricing.commissions,
    -- The part of the amount of the movement that is given back.
    amount bigint NOT NULL CHECK (amount > 0),
    cause_id uuid NOT NULL
);
CREATE INDEX returns_by_movement ON pricing.returns (movement_id);
SELECT kit.keep('pricing.returns', 'history');
CREATE TABLE pricing.return_lines (
    return_id uuid NOT NULL REFERENCES pricing.returns,
    movement_id uuid NOT NULL,
    receiver text NOT NULL,
    gross bigint NOT NULL CHECK (gross > 0),
    net bigint NOT NULL CHECK (net >= 0),
    taken_now bigint NOT NULL CHECK (taken_now >= 0),
    owed bigint NOT NULL CHECK (owed >= 0),
    cause_id uuid NOT NULL,
    PRIMARY KEY (return_id, receiver),
    FOREIGN KEY (movement_id, receiver) REFERENCES pricing.commission_lines,
    CHECK (net <= gross AND taken_now + owed = net)
);
CREATE INDEX return_lines_by_line ON pricing.return_lines (movement_id, receiver);
SELECT kit.keep('pricing.return_lines', 'history');
CREATE TABLE pricing.return_taxes (
    return_id uuid NOT NULL,
    receiver text NOT NULL,
    code text NOT NULL,
    account text NOT NULL,
    amount bigint NOT NULL CHECK (amount > 0),
    cause_id uuid NOT NULL,
    PRIMARY KEY (return_id, receiver, code),
    FOREIGN KEY (return_id, receiver) REFERENCES pricing.return_lines
);
SELECT kit.keep('pricing.return_taxes', 'history');

-- Debts and sums of a pair are opened empty by the module and changed by the entries only.
CREATE FUNCTION pricing.guard_sum() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF current_user = 'wallet_owner'
        OR (TG_OP = 'UPDATE' AND to_jsonb(NEW) - 'cause_id' = to_jsonb(OLD) - 'cause_id')
        OR (TG_OP = 'INSERT' AND coalesce((to_jsonb(NEW) ->> 'owed')::bigint, 0) = 0
            AND coalesce((to_jsonb(NEW) ->> 'amount')::bigint, 0) = 0
            AND coalesce((to_jsonb(NEW) ->> 'charges')::bigint, 0) = 0
            AND coalesce((to_jsonb(NEW) ->> 'commission')::bigint, 0) = 0) THEN
        RETURN NEW;
    END IF;
    RAISE EXCEPTION 'a sum is changed by its entries only'
        USING ERRCODE = 'insufficient_privilege';
END;
$$;
CREATE TRIGGER sum_guarded BEFORE INSERT OR UPDATE ON pricing.debts
    FOR EACH ROW EXECUTE FUNCTION pricing.guard_sum();
ALTER TABLE pricing.debts ENABLE ALWAYS TRIGGER sum_guarded;
CREATE TRIGGER sum_guarded BEFORE INSERT OR UPDATE ON pricing.pair_sums
    FOR EACH ROW EXECUTE FUNCTION pricing.guard_sum();
ALTER TABLE pricing.pair_sums ENABLE ALWAYS TRIGGER sum_guarded;

CREATE FUNCTION pricing.add_pair_sum() RETURNS trigger
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    UPDATE pricing.pair_sums AS s SET amount = s.amount + NEW.amount,
        charges = s.charges + NEW.charges, commission = s.commission + NEW.total
    WHERE s.pair = NEW.pair AND s.movement_type = NEW.movement_type
        AND s.currency = NEW.currency AND s.period_end = NEW.pair_end;
    IF NOT FOUND AND NEW.pair IS NOT NULL THEN
        RAISE EXCEPTION 'no sum of the pair'
            USING ERRCODE = 'check_violation', CONSTRAINT = 'commissions_pair';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER pair_added AFTER INSERT ON pricing.commissions
    FOR EACH ROW EXECUTE FUNCTION pricing.add_pair_sum();
ALTER TABLE pricing.commissions ENABLE ALWAYS TRIGGER pair_added;

-- What is owed is paid first from a new commission.
CREATE FUNCTION pricing.pay_debt() RETURNS trigger
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    unit text;
    due bigint;
BEGIN
    SELECT c.currency INTO unit FROM pricing.commissions AS c WHERE c.movement_id = NEW.movement_id;
    SELECT d.owed INTO due FROM pricing.debts AS d
        WHERE d.party = NEW.party AND d.currency = unit FOR UPDATE;
    IF NEW.paid_to_debt <> least(NEW.net, coalesce(due, 0)) THEN
        RAISE EXCEPTION 'a debt is paid first'
            USING ERRCODE = 'check_violation', CONSTRAINT = 'lines_pay_debt';
    END IF;
    UPDATE pricing.debts AS d SET owed = d.owed - NEW.paid_to_debt
        WHERE d.party = NEW.party AND d.currency = unit AND NEW.paid_to_debt > 0;
    RETURN NEW;
END;
$$;
CREATE TRIGGER debt_paid BEFORE INSERT ON pricing.commission_lines
    FOR EACH ROW EXECUTE FUNCTION pricing.pay_debt();
ALTER TABLE pricing.commission_lines ENABLE ALWAYS TRIGGER debt_paid;

-- All returns together give back no more than the movement, and no line more than it got.
CREATE FUNCTION pricing.take_return() RETURNS trigger
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    booked pricing.commissions%ROWTYPE;
    back bigint;
BEGIN
    SELECT * INTO booked FROM pricing.commissions AS c
        WHERE c.movement_id = NEW.movement_id FOR UPDATE;
    SELECT coalesce(sum(r.amount), 0) INTO back FROM pricing.returns AS r
        WHERE r.movement_id = NEW.movement_id;
    IF back + NEW.amount > booked.amount THEN
        RAISE EXCEPTION 'more given back than moved'
            USING ERRCODE = 'check_violation', CONSTRAINT = 'returns_within_amount';
    END IF;
    -- A movement that is given back as a whole no longer counts for its pair.
    IF back + NEW.amount = booked.amount AND booked.pair IS NOT NULL THEN
        UPDATE pricing.pair_sums AS s SET amount = s.amount - booked.amount,
            charges = s.charges - booked.charges, commission = s.commission - booked.total
        WHERE s.pair = booked.pair AND s.movement_type = booked.movement_type
            AND s.currency = booked.currency AND s.period_end = booked.pair_end;
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER return_taken BEFORE INSERT ON pricing.returns
    FOR EACH ROW EXECUTE FUNCTION pricing.take_return();
ALTER TABLE pricing.returns ENABLE ALWAYS TRIGGER return_taken;

CREATE FUNCTION pricing.take_return_line() RETURNS trigger
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    line pricing.commission_lines%ROWTYPE;
    gross_back bigint;
    net_back bigint;
BEGIN
    IF NOT EXISTS (SELECT FROM pricing.returns AS r
        WHERE r.return_id = NEW.return_id AND r.movement_id = NEW.movement_id) THEN
        RAISE EXCEPTION 'line of another movement'
            USING ERRCODE = 'check_violation', CONSTRAINT = 'return_lines_movement';
    END IF;
    SELECT * INTO line FROM pricing.commission_lines AS l
        WHERE l.movement_id = NEW.movement_id AND l.receiver = NEW.receiver;
    SELECT coalesce(sum(t.gross), 0), coalesce(sum(t.net), 0) INTO gross_back, net_back
        FROM pricing.return_lines AS t
        WHERE t.movement_id = NEW.movement_id AND t.receiver = NEW.receiver;
    IF gross_back + NEW.gross > line.gross OR net_back + NEW.net > line.net THEN
        RAISE EXCEPTION 'more taken back than given'
            USING ERRCODE = 'check_violation', CONSTRAINT = 'returns_within_line';
    END IF;
    UPDATE pricing.debts AS d SET owed = d.owed + NEW.owed
        WHERE d.party = line.party AND d.currency =
            (SELECT c.currency FROM pricing.commissions AS c WHERE c.movement_id = NEW.movement_id);
    IF NOT FOUND AND NEW.owed > 0 THEN
        RAISE EXCEPTION 'no place for the debt'
            USING ERRCODE = 'check_violation', CONSTRAINT = 'return_lines_debt';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER return_line_taken BEFORE INSERT ON pricing.return_lines
    FOR EACH ROW EXECUTE FUNCTION pricing.take_return_line();
ALTER TABLE pricing.return_lines ENABLE ALWAYS TRIGGER return_line_taken;

-- At the end of the transaction every commission adds up to the unit.
CREATE FUNCTION pricing.check_commission() RETURNS trigger
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF (SELECT c.total <> coalesce((SELECT sum(l.gross) FROM pricing.commission_lines AS l
                WHERE l.movement_id = c.movement_id), 0)
            FROM pricing.commissions AS c WHERE c.movement_id = NEW.movement_id)
        OR EXISTS (SELECT FROM pricing.commission_lines AS l
            WHERE l.movement_id = NEW.movement_id AND l.gross <> l.net + coalesce(
                (SELECT sum(t.amount) FROM pricing.commission_taxes AS t
                    WHERE t.movement_id = l.movement_id AND t.receiver = l.receiver), 0)) THEN
        RAISE EXCEPTION 'a commission does not add up'
            USING ERRCODE = 'check_violation', CONSTRAINT = 'commissions_add_up';
    END IF;
    RETURN NULL;
END;
$$;
CREATE CONSTRAINT TRIGGER adds_up AFTER INSERT ON pricing.commissions
    DEFERRABLE INITIALLY DEFERRED FOR EACH ROW EXECUTE FUNCTION pricing.check_commission();
CREATE CONSTRAINT TRIGGER adds_up AFTER INSERT ON pricing.commission_lines
    DEFERRABLE INITIALLY DEFERRED FOR EACH ROW EXECUTE FUNCTION pricing.check_commission();
CREATE CONSTRAINT TRIGGER adds_up AFTER INSERT ON pricing.commission_taxes
    DEFERRABLE INITIALLY DEFERRED FOR EACH ROW EXECUTE FUNCTION pricing.check_commission();
ALTER TABLE pricing.commissions ENABLE ALWAYS TRIGGER adds_up;
ALTER TABLE pricing.commission_lines ENABLE ALWAYS TRIGGER adds_up;
ALTER TABLE pricing.commission_taxes ENABLE ALWAYS TRIGGER adds_up;
