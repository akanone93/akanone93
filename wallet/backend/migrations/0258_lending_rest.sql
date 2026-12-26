-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- What the first build of write-off and fraud left open: recoveries (LND-093) and the removal
-- of the bureau record after fraud (LND-094).

-- Whether `movement` booked the payment as `loan_recovery`, against the loss already.
ALTER TABLE lending.allocation ADD COLUMN recovery boolean NOT NULL DEFAULT false;

CREATE OR REPLACE FUNCTION lending.apply_allocation() RETURNS trigger
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    held lending.loan;
BEGIN
    IF TG_OP = 'UPDATE' THEN
        IF to_jsonb(NEW) - 'excess_returned' <> to_jsonb(OLD) - 'excess_returned'
            OR (OLD.excess_returned AND NOT NEW.excess_returned) THEN
            RAISE EXCEPTION 'an allocation stays' USING ERRCODE = 'WC003';
        END IF;
        RETURN NEW;
    END IF;
    SELECT l.* INTO held FROM lending.loan AS l WHERE l.id = NEW.loan_id FOR UPDATE;
    IF NEW.excess_returned OR held.currency <> NEW.currency
        OR held.state NOT IN
            ('active', 'overdue', 'restructured', 'repaid', 'cancelled', 'written_off')
        OR (held.state IN ('repaid', 'cancelled') AND NEW.excess <> NEW.amount)
        -- A recovery is a payment on a claim that has left the books.
        OR (NEW.recovery AND held.state IN ('active', 'overdue', 'restructured')) THEN
        RAISE EXCEPTION 'nothing can be paid so' USING ERRCODE = 'WC003';
    END IF;
    -- A part above what is owed breaks a check of the loan.
    IF NEW.excess < NEW.amount THEN
        UPDATE lending.loan SET costs_due = held.costs_due - NEW.costs,
            penalty_due = held.penalty_due - NEW.penalty,
            interest_due = held.interest_due - NEW.interest,
            outstanding = held.outstanding - NEW.principal,
            claim_remaining = CASE WHEN held.state = 'written_off'
                THEN greatest(held.claim_remaining - (NEW.amount - NEW.excess), 0)
                ELSE held.claim_remaining END
        WHERE id = NEW.loan_id;
        -- Booked as a repayment on what was written off: that part of the write-off is
        -- taken back, so that the books say what `loan_recovery` would have said.
        IF held.state = 'written_off' AND NOT NEW.recovery THEN
            INSERT INTO lending.posting (loan_id, origin, number, account, amount)
            SELECT NEW.loan_id, 'writeoff', coalesce(max(p.number), 0) + 1, 'income',
                NEW.excess - NEW.amount
            FROM lending.posting AS p
            WHERE p.loan_id = NEW.loan_id AND p.origin = 'writeoff';
        END IF;
    END IF;
    RETURN NEW;
END;
$$;

-- One removal record for each loan that was confirmed as fraud, until the bureau took it.
CREATE TABLE lending.removal (
    loan_id text PRIMARY KEY REFERENCES lending.fraud (loan_id),
    sent boolean NOT NULL DEFAULT false,
    cause_id uuid NOT NULL
);
CREATE INDEX removal_open ON lending.removal (loan_id) WHERE NOT sent;
SELECT kit.keep('lending.removal', 'state');

CREATE FUNCTION lending.follow_removal() RETURNS trigger
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    INSERT INTO lending.removal (loan_id) VALUES (NEW.loan_id);
    RETURN NULL;
END;
$$;
CREATE TRIGGER removal AFTER INSERT ON lending.fraud
    FOR EACH ROW EXECUTE FUNCTION lending.follow_removal();
ALTER TABLE lending.fraud ENABLE ALWAYS TRIGGER removal;

CREATE FUNCTION lending.guard_removal() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF NEW.loan_id <> OLD.loan_id OR (OLD.sent AND NOT NEW.sent) THEN
        RAISE EXCEPTION 'a removal stays' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard BEFORE UPDATE ON lending.removal
    FOR EACH ROW EXECUTE FUNCTION lending.guard_removal();
ALTER TABLE lending.removal ENABLE ALWAYS TRIGGER guard;
