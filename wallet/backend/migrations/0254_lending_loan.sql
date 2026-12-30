-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- Loans (§2.5, §3.2). A loan exists only for an accepted offer and a reservation of exposure;
-- its balances are changed by the triggers of accruals and allocations, never by a statement.

CREATE TABLE lending.loan (
    id text PRIMARY KEY CHECK (id ~ '^lon_[0-9a-z]{26}$'),
    application_id text NOT NULL UNIQUE REFERENCES lending.application (id),
    offer_version integer NOT NULL,
    borrower text NOT NULL,
    party_id text NOT NULL,
    product_code text NOT NULL,
    product_version integer NOT NULL,
    currency text NOT NULL CHECK (currency ~ '^[A-Z]{3}$'),
    principal bigint NOT NULL CHECK (principal > 0),
    paid_out bigint NOT NULL CHECK (paid_out > 0 AND paid_out <= principal),
    total_cost bigint NOT NULL CHECK (total_cost >= 0),
    monthly_load bigint NOT NULL CHECK (monthly_load > 0),
    payout_target text NOT NULL,
    first_due_days integer NOT NULL,
    schedule jsonb NOT NULL,
    state text NOT NULL CHECK (state IN ('accepted', 'disbursing', 'active', 'overdue',
        'restructured', 'repaid', 'written_off', 'cancelled')),
    outstanding bigint NOT NULL CHECK (outstanding >= 0 AND outstanding <= principal),
    interest_due bigint NOT NULL DEFAULT 0 CHECK (interest_due >= 0),
    penalty_due bigint NOT NULL DEFAULT 0 CHECK (penalty_due >= 0),
    costs_due bigint NOT NULL DEFAULT 0 CHECK (costs_due >= 0),
    accrued_to date,
    period_fraction numeric(39, 0) NOT NULL DEFAULT 0 CHECK (period_fraction >= 0),
    period_posted bigint NOT NULL DEFAULT 0,
    disbursed_on date,
    movement_id text UNIQUE CHECK (movement_id ~ '^mov_[0-9a-z]{26}$'),
    failure_code text CHECK (failure_code ~ '^[a-z][a-z0-9_]{0,39}$'),
    contract_sent boolean NOT NULL DEFAULT false,
    auto_state text NOT NULL DEFAULT 'off' CHECK (auto_state IN ('off', 'on', 'ending')),
    auto_source text CHECK (auto_source ~ '^wal_[0-9a-z]{26}$'),
    auto_partial boolean NOT NULL DEFAULT false,
    mandate_ref text CHECK (char_length(mandate_ref) BETWEEN 1 AND 128),
    version integer NOT NULL DEFAULT 1,
    cause_id uuid NOT NULL,
    FOREIGN KEY (application_id, offer_version) REFERENCES lending.offer,
    CHECK (state NOT IN ('active', 'overdue', 'restructured', 'repaid')
        OR (movement_id IS NOT NULL AND disbursed_on IS NOT NULL)),
    CHECK (state <> 'repaid' OR (outstanding, interest_due, penalty_due, costs_due) = (0, 0, 0, 0)),
    CHECK (auto_state <> 'on' OR (mandate_ref IS NOT NULL AND auto_source IS NOT NULL))
);
CREATE INDEX loan_borrower ON lending.loan (borrower, id);
CREATE INDEX loan_waiting ON lending.loan (id) WHERE state IN ('accepted', 'disbursing');
CREATE INDEX loan_unsent ON lending.loan (id) WHERE NOT contract_sent;
CREATE INDEX loan_auto ON lending.loan (id) WHERE auto_state <> 'off';
SELECT kit.keep('lending.loan', 'state');

CREATE FUNCTION lending.guard_loan() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF TG_OP = 'INSERT' THEN
        IF NEW.state <> 'accepted' OR NEW.outstanding <> NEW.principal
            OR (NEW.interest_due, NEW.penalty_due, NEW.costs_due) <> (0, 0, 0)
            OR NEW.movement_id IS NOT NULL OR NEW.auto_state <> 'off' OR NOT EXISTS (
                SELECT 1 FROM lending.offer AS o
                    JOIN lending.application AS a ON a.id = o.application_id
                WHERE o.application_id = NEW.application_id AND o.version = NEW.offer_version
                    AND o.accepted_at IS NOT NULL AND a.state = 'accepted'
                    AND o.amount_minor = NEW.principal AND o.currency = NEW.currency
                    AND a.borrower = NEW.borrower AND a.payout_target = NEW.payout_target) THEN
            RAISE EXCEPTION 'a loan follows an accepted offer' USING ERRCODE = 'WC003';
        END IF;
        RETURN NEW;
    END IF;
    IF (NEW.id, NEW.application_id, NEW.offer_version, NEW.borrower, NEW.party_id,
            NEW.currency, NEW.principal, NEW.paid_out, NEW.total_cost, NEW.payout_target)
        IS DISTINCT FROM (OLD.id, OLD.application_id, OLD.offer_version, OLD.borrower,
            OLD.party_id, OLD.currency, OLD.principal, OLD.paid_out, OLD.total_cost,
            OLD.payout_target) THEN
        RAISE EXCEPTION 'what a loan is made of stays' USING ERRCODE = 'WC003';
    END IF;
    -- Balances change only from the trigger of an accrual or an allocation: a statement of
    -- its own is at the depth of one.
    IF pg_trigger_depth() < 2 AND (NEW.outstanding, NEW.interest_due, NEW.penalty_due,
            NEW.costs_due, NEW.accrued_to, NEW.period_fraction, NEW.period_posted,
            NEW.monthly_load)
        IS DISTINCT FROM (OLD.outstanding, OLD.interest_due, OLD.penalty_due, OLD.costs_due,
            OLD.accrued_to, OLD.period_fraction, OLD.period_posted, OLD.monthly_load) THEN
        RAISE EXCEPTION 'a balance follows a booked row' USING ERRCODE = 'WC003';
    END IF;
    IF NEW.state <> OLD.state AND (OLD.state, NEW.state) NOT IN (
        ('accepted', 'disbursing'), ('disbursing', 'active'), ('disbursing', 'cancelled'),
        ('active', 'overdue'), ('restructured', 'overdue'), ('overdue', 'active'),
        ('overdue', 'restructured'), ('active', 'restructured'), ('active', 'repaid'),
        ('overdue', 'repaid'), ('restructured', 'repaid'), ('active', 'cancelled'),
        ('overdue', 'cancelled'), ('restructured', 'cancelled'), ('overdue', 'written_off'),
        ('restructured', 'written_off'), ('active', 'written_off'),
        ('written_off', 'cancelled')) THEN
        RAISE EXCEPTION 'no such change of state' USING ERRCODE = 'WC003';
    END IF;
    IF OLD.movement_id IS NOT NULL AND NEW.movement_id IS DISTINCT FROM OLD.movement_id THEN
        RAISE EXCEPTION 'a loan is paid out once' USING ERRCODE = 'WC003';
    END IF;
    IF OLD.disbursed_on IS NOT NULL AND (NEW.disbursed_on, NEW.schedule)
        IS DISTINCT FROM (OLD.disbursed_on, OLD.schedule) THEN
        RAISE EXCEPTION 'the schedule of a paid loan stays' USING ERRCODE = 'WC003';
    END IF;
    IF OLD.state = 'disbursing' AND NEW.state = 'active' THEN
        NEW.accrued_to := NEW.disbursed_on;
    END IF;
    IF OLD.state = 'disbursing' AND NEW.state = 'cancelled' THEN
        NEW.outstanding := 0;
    END IF;
    NEW.version := OLD.version + 1;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard BEFORE INSERT OR UPDATE ON lending.loan
    FOR EACH ROW EXECUTE FUNCTION lending.guard_loan();
ALTER TABLE lending.loan ENABLE ALWAYS TRIGGER guard;

-- The exposure follows the loan: taken by it, lowered with the principal, freed at its end.
CREATE FUNCTION lending.follow_loan() RETURNS trigger
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF TG_OP = 'INSERT' THEN
        UPDATE lending.exposure SET state = 'loan'
        WHERE reference = NEW.application_id AND borrower = NEW.borrower
            AND currency = NEW.currency AND amount_minor = NEW.principal AND state = 'reserved';
        IF NOT FOUND THEN
            RAISE EXCEPTION 'a loan needs a reservation' USING ERRCODE = 'WC003';
        END IF;
    ELSIF NEW.state IN ('repaid', 'cancelled') OR NEW.outstanding = 0 THEN
        UPDATE lending.exposure SET state = 'released'
        WHERE reference = NEW.application_id AND state = 'loan';
    ELSIF NEW.outstanding < OLD.outstanding THEN
        UPDATE lending.exposure SET amount_minor = NEW.outstanding
        WHERE reference = NEW.application_id AND state = 'loan';
    END IF;
    RETURN NULL;
END;
$$;
CREATE TRIGGER follow AFTER INSERT OR UPDATE ON lending.loan
    FOR EACH ROW EXECUTE FUNCTION lending.follow_loan();
ALTER TABLE lending.loan ENABLE ALWAYS TRIGGER follow;
