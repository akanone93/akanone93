-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
-- Budgets (INS-030 to INS-033). The number of budgets, one active budget for a category,
-- currency and time, at most one period's amount carried over and no second alert are rules of
-- the database.

CREATE TABLE insight.budget (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    party_id text NOT NULL,
    consent_no bigint NOT NULL,
    category text NOT NULL,
    currency text NOT NULL CHECK (currency ~ '^[A-Z]{3}$'),
    amount bigint NOT NULL CHECK (amount > 0),
    period text NOT NULL CHECK (period IN ('month', 'custom')),
    start_day smallint NOT NULL CHECK (start_day BETWEEN 1 AND 28),
    from_date date,
    to_date date,
    carry_over boolean NOT NULL,
    state text NOT NULL CHECK (state IN ('active', 'paused', 'ended')),
    created_on date NOT NULL,
    etag bigint NOT NULL DEFAULT 1 CHECK (etag > 0),
    cause_id uuid NOT NULL,
    UNIQUE (id, party_id),
    CHECK ((period = 'custom') = (from_date IS NOT NULL AND to_date IS NOT NULL)),
    CHECK (from_date IS NULL OR to_date - from_date BETWEEN 0 AND 731),
    CHECK (category = 'total'
        OR category IN ('housing', 'utilities', 'food', 'transport', 'shopping', 'health',
            'education', 'family', 'leisure', 'giving', 'finance', 'cash', 'other')
        OR (insight.is_category(category) AND category NOT LIKE 'income.%'))
);
CREATE INDEX budget_party ON insight.budget (party_id, category, currency);
SELECT kit.keep('insight.budget', 'passing');
CREATE TRIGGER a_consent BEFORE INSERT OR UPDATE ON insight.budget
    FOR EACH ROW EXECUTE FUNCTION insight.guard_consent();
ALTER TABLE insight.budget ENABLE ALWAYS TRIGGER a_consent;

-- Runs after a_consent, which holds the person's status: two budgets of one person are checked
-- one after the other. 50 is the largest insight.maxBudgets.
CREATE FUNCTION insight.guard_budget() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF TG_OP = 'UPDATE' AND (OLD.state = 'ended' OR NEW.id <> OLD.id
        OR NEW.category <> OLD.category OR NEW.currency <> OLD.currency
        OR NEW.period <> OLD.period OR NEW.start_day <> OLD.start_day
        OR NEW.from_date IS DISTINCT FROM OLD.from_date
        OR NEW.to_date IS DISTINCT FROM OLD.to_date OR NEW.created_on <> OLD.created_on
        OR NEW.etag < OLD.etag) THEN
        RAISE EXCEPTION 'a budget does not change in this way' USING ERRCODE = 'WC003';
    END IF;
    IF TG_OP = 'INSERT' AND (SELECT count(*) FROM insight.budget AS b
        WHERE b.party_id = NEW.party_id AND b.state <> 'ended') >= 50 THEN
        RAISE EXCEPTION 'too many budgets' USING ERRCODE = 'WC003';
    END IF;
    IF NEW.state = 'active' AND EXISTS (SELECT 1 FROM insight.budget AS b
        WHERE b.party_id = NEW.party_id AND b.category = NEW.category
            AND b.currency = NEW.currency AND b.state = 'active' AND b.id <> NEW.id
            AND daterange(coalesce(b.from_date, b.created_on), b.to_date, '[]')
                && daterange(coalesce(NEW.from_date, NEW.created_on), NEW.to_date, '[]')) THEN
        RAISE EXCEPTION 'a budget for this category and time is active' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER b_guard BEFORE INSERT OR UPDATE ON insight.budget
    FOR EACH ROW EXECUTE FUNCTION insight.guard_budget();
ALTER TABLE insight.budget ENABLE ALWAYS TRIGGER b_guard;

CREATE TABLE insight.budget_period (
    budget_id uuid NOT NULL,
    start_date date NOT NULL,
    end_date date NOT NULL CHECK (end_date >= start_date),
    party_id text NOT NULL,
    consent_no bigint NOT NULL,
    base bigint NOT NULL CHECK (base > 0),
    carried bigint NOT NULL,
    spent bigint NOT NULL CHECK (spent >= 0),
    alerted_80 boolean NOT NULL,
    alerted_100 boolean NOT NULL,
    cause_id uuid NOT NULL,
    PRIMARY KEY (budget_id, start_date),
    FOREIGN KEY (budget_id, party_id) REFERENCES insight.budget (id, party_id),
    CONSTRAINT carried_one_period CHECK (carried >= 0 AND carried <= base)
);
CREATE INDEX budget_period_party ON insight.budget_period (party_id, budget_id, start_date);
SELECT kit.keep('insight.budget_period', 'passing');
CREATE TRIGGER a_consent BEFORE INSERT OR UPDATE ON insight.budget_period
    FOR EACH ROW EXECUTE FUNCTION insight.guard_consent();
ALTER TABLE insight.budget_period ENABLE ALWAYS TRIGGER a_consent;

CREATE FUNCTION insight.guard_period() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    -- A row that moved to another period would free its period for a second alert.
    IF NEW.budget_id <> OLD.budget_id OR NEW.start_date <> OLD.start_date
        OR NEW.party_id <> OLD.party_id THEN
        RAISE EXCEPTION 'a period stays the period it is' USING ERRCODE = 'WC003';
    END IF;
    IF (OLD.alerted_80 AND NOT NEW.alerted_80) OR (OLD.alerted_100 AND NOT NEW.alerted_100) THEN
        RAISE EXCEPTION 'an alert that was sent stays sent' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER b_guard BEFORE UPDATE ON insight.budget_period
    FOR EACH ROW EXECUTE FUNCTION insight.guard_period();
ALTER TABLE insight.budget_period ENABLE ALWAYS TRIGGER b_guard;

CREATE OR REPLACE FUNCTION insight.erase(p_party text) RETURNS boolean
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    PERFORM 1 FROM insight.status AS s
    WHERE s.party_id = p_party AND s.state = 'erasing' FOR NO KEY UPDATE;
    IF NOT FOUND THEN
        RETURN false;
    END IF;
    DELETE FROM insight.request WHERE party_id = p_party;
    DELETE FROM insight.budget_period WHERE party_id = p_party;
    DELETE FROM insight.budget WHERE party_id = p_party;
    DELETE FROM insight.part WHERE party_id = p_party;
    DELETE FROM insight.entry WHERE party_id = p_party;
    DELETE FROM insight.receiver_rule WHERE party_id = p_party;
    UPDATE insight.status SET state = 'off', erase_due_at = NULL, consent_record_id = NULL
    WHERE party_id = p_party;
    RETURN true;
END;
$$;

REVOKE DELETE ON insight.budget, insight.budget_period FROM insight_write;
