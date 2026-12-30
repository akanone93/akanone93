-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
-- Categories (INS-010 to INS-017): one classification for each entry, what the customer chose,
-- and the one function that says what counts in sums.

CREATE FUNCTION insight.is_category(code text) RETURNS boolean
LANGUAGE sql IMMUTABLE SET search_path = pg_catalog, pg_temp AS $$
SELECT code = ANY (ARRAY[
    'income.salary', 'income.business', 'income.transfers_in', 'income.remittance',
    'income.benefits', 'income.other_income',
    'housing.rent', 'housing.repairs', 'housing.furnishings', 'housing.household_goods',
    'utilities.electricity', 'utilities.water', 'utilities.gas_fuel', 'utilities.internet',
    'utilities.airtime_data',
    'food.groceries', 'food.restaurants', 'food.takeaway', 'food.drinks',
    'transport.public', 'transport.taxi', 'transport.fuel', 'transport.vehicle',
    'transport.parking_tolls',
    'shopping.clothing', 'shopping.electronics', 'shopping.personal_care', 'shopping.general',
    'health.pharmacy', 'health.medical', 'health.insurance_health',
    'education.school_fees', 'education.books', 'education.courses',
    'family.childcare', 'family.support_sent', 'family.gifts', 'family.events',
    'leisure.travel', 'leisure.entertainment', 'leisure.sport', 'leisure.subscriptions',
    'giving.religious', 'giving.charity', 'giving.community_groups',
    'finance.loan_repayment', 'finance.savings', 'finance.fees', 'finance.taxes',
    'finance.insurance_other',
    'cash.withdrawal',
    'other.business_expense', 'other.government', 'other.transfers_out',
    'other.uncategorised'])
$$;

-- A version of insight.categoryRules that was tried on its test set (INS-015). A version that
-- assigns less than 90% of the value correctly does not enter.
CREATE TABLE insight.rule_version (
    version integer PRIMARY KEY CHECK (version > 0),
    digest text NOT NULL CHECK (digest ~ '^[0-9a-f]{64}$'),
    correct bigint NOT NULL CHECK (correct >= 0),
    total bigint NOT NULL CHECK (total > 0 AND total >= correct),
    admitted_at timestamptz NOT NULL DEFAULT transaction_timestamp(),
    cause_id uuid NOT NULL,
    CONSTRAINT rules_quality CHECK (correct::numeric * 10 >= total::numeric * 9)
);
SELECT kit.keep('insight.rule_version', 'history');

-- One classification for each entry. Names and words are never stored: the receiver is a
-- party ID or a keyed hash.
CREATE TABLE insight.entry (
    entry_id uuid PRIMARY KEY,
    party_id text NOT NULL,
    consent_no bigint NOT NULL,
    state smallint NOT NULL CHECK (state BETWEEN 1 AND 3),
    direction text NOT NULL CHECK (direction IN ('in', 'out')),
    currency text NOT NULL CHECK (currency ~ '^[A-Z]{3}$'),
    amount bigint NOT NULL CHECK (amount >= 0),
    booked_on date NOT NULL,
    receiver_key text CHECK (receiver_key ~ '^(pty_[0-9a-z]{26}|h\.[0-9a-f]{64})$'),
    category text NOT NULL CHECK (insight.is_category(category)),
    source text NOT NULL CHECK (source IN ('type', 'merchant_category', 'biller_kind', 'payee',
        'words', 'customer', 'default')),
    kind text NOT NULL CHECK (kind IN ('plain', 'cash', 'own', 'undo')),
    original_entry uuid,
    rule_version integer NOT NULL REFERENCES insight.rule_version (version),
    etag bigint NOT NULL DEFAULT 1 CHECK (etag > 0),
    cause_id uuid NOT NULL,
    CONSTRAINT income_comes_in CHECK (category NOT LIKE 'income.%' OR direction = 'in'),
    CONSTRAINT cash_is_withdrawal CHECK (kind <> 'cash' OR category = 'cash.withdrawal'),
    CONSTRAINT undo_names_original CHECK ((kind = 'undo') = (original_entry IS NOT NULL))
);
CREATE INDEX entry_day ON insight.entry (party_id, booked_on, entry_id);
CREATE INDEX entry_receiver ON insight.entry (party_id, receiver_key)
    WHERE receiver_key IS NOT NULL;
CREATE INDEX entry_original ON insight.entry (party_id, original_entry)
    WHERE original_entry IS NOT NULL;
SELECT kit.keep('insight.entry', 'passing');
CREATE TRIGGER a_consent BEFORE INSERT OR UPDATE ON insight.entry
    FOR EACH ROW EXECUTE FUNCTION insight.guard_consent();
ALTER TABLE insight.entry ENABLE ALWAYS TRIGGER a_consent;

-- An entry never goes back to an earlier state, a final entry keeps its amount and day, and a
-- choice of the customer changes only by a new choice, which raises the version (INS-013).
CREATE FUNCTION insight.guard_entry() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF NEW.entry_id <> OLD.entry_id OR NEW.direction <> OLD.direction
        OR NEW.kind <> OLD.kind OR NEW.currency <> OLD.currency
        OR NEW.original_entry IS DISTINCT FROM OLD.original_entry
        OR NEW.state < OLD.state OR NEW.etag < OLD.etag
        OR (OLD.state <> 1 AND (NEW.amount <> OLD.amount OR NEW.booked_on <> OLD.booked_on)) THEN
        RAISE EXCEPTION 'an entry does not change in this way' USING ERRCODE = 'WC003';
    END IF;
    IF OLD.source = 'customer' AND (NEW.source <> 'customer'
        OR (NEW.category <> OLD.category AND NEW.etag <> OLD.etag + 1)) THEN
        RAISE EXCEPTION 'the choice of the customer stays' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER b_guard BEFORE UPDATE ON insight.entry
    FOR EACH ROW EXECUTE FUNCTION insight.guard_entry();
ALTER TABLE insight.entry ENABLE ALWAYS TRIGGER b_guard;

-- The staff figures of every page must not read every entry: one row of counts for a person,
-- kept by the database in the statement that writes the entries.
CREATE TABLE insight.tally (
    party_id text PRIMARY KEY CHECK (party_id ~ '^pty_[0-9a-z]{26}$'),
    total bigint NOT NULL CHECK (total >= 0),
    corrected bigint NOT NULL CHECK (corrected >= 0 AND corrected <= total),
    cause_id uuid NOT NULL
);
SELECT kit.keep('insight.tally', 'passing');

CREATE FUNCTION insight.count_added() RETURNS trigger
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    INSERT INTO insight.tally AS t (party_id, total, corrected)
    SELECT a.party_id, count(*), count(*) FILTER (WHERE a.source = 'customer')
    FROM added AS a GROUP BY a.party_id
    ON CONFLICT (party_id) DO UPDATE
        SET total = t.total + excluded.total, corrected = t.corrected + excluded.corrected;
    RETURN NULL;
END;
$$;
CREATE TRIGGER tally_added AFTER INSERT ON insight.entry
    REFERENCING NEW TABLE AS added FOR EACH STATEMENT EXECUTE FUNCTION insight.count_added();
ALTER TABLE insight.entry ENABLE ALWAYS TRIGGER tally_added;

CREATE FUNCTION insight.count_changed() RETURNS trigger
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    UPDATE insight.tally AS t SET corrected = t.corrected + d.more
    FROM (SELECT x.party_id, sum(x.one) AS more FROM (
            SELECT n.party_id, 1 AS one FROM after_change AS n WHERE n.source = 'customer'
            UNION ALL
            SELECT o.party_id, -1 FROM before_change AS o WHERE o.source = 'customer') AS x
        GROUP BY x.party_id HAVING sum(x.one) <> 0) AS d
    WHERE t.party_id = d.party_id;
    RETURN NULL;
END;
$$;
CREATE TRIGGER tally_changed AFTER UPDATE ON insight.entry
    REFERENCING OLD TABLE AS before_change NEW TABLE AS after_change
    FOR EACH STATEMENT EXECUTE FUNCTION insight.count_changed();
ALTER TABLE insight.entry ENABLE ALWAYS TRIGGER tally_changed;

CREATE FUNCTION insight.count_removed() RETURNS trigger
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    UPDATE insight.tally AS t SET total = t.total - d.total, corrected = t.corrected - d.corrected
    FROM (SELECT r.party_id, count(*) AS total,
            count(*) FILTER (WHERE r.source = 'customer') AS corrected
        FROM removed AS r GROUP BY r.party_id) AS d
    WHERE t.party_id = d.party_id;
    RETURN NULL;
END;
$$;
CREATE TRIGGER tally_removed AFTER DELETE ON insight.entry
    REFERENCING OLD TABLE AS removed FOR EACH STATEMENT
    EXECUTE FUNCTION insight.count_removed();
ALTER TABLE insight.entry ENABLE ALWAYS TRIGGER tally_removed;
REVOKE INSERT, UPDATE, DELETE ON insight.tally FROM insight_write;

CREATE TABLE insight.receiver_rule (
    party_id text NOT NULL,
    receiver_key text NOT NULL,
    category text NOT NULL CHECK (insight.is_category(category)
        AND category <> 'cash.withdrawal'),
    consent_no bigint NOT NULL,
    set_at timestamptz NOT NULL,
    cause_id uuid NOT NULL,
    PRIMARY KEY (party_id, receiver_key)
);
SELECT kit.keep('insight.receiver_rule', 'passing');
CREATE TRIGGER a_consent BEFORE INSERT OR UPDATE ON insight.receiver_rule
    FOR EACH ROW EXECUTE FUNCTION insight.guard_consent();
ALTER TABLE insight.receiver_rule ENABLE ALWAYS TRIGGER a_consent;

-- The parts of a divided cash withdrawal (INS-012).
CREATE TABLE insight.part (
    entry_id uuid NOT NULL REFERENCES insight.entry (entry_id) ON DELETE CASCADE,
    position smallint NOT NULL CHECK (position BETWEEN 1 AND 20),
    party_id text NOT NULL,
    consent_no bigint NOT NULL,
    category text NOT NULL CHECK (insight.is_category(category) AND category NOT LIKE 'income.%'),
    amount bigint NOT NULL CHECK (amount > 0),
    cause_id uuid NOT NULL,
    PRIMARY KEY (entry_id, position)
);
CREATE INDEX part_party ON insight.part (party_id);
SELECT kit.keep('insight.part', 'passing');
CREATE TRIGGER a_consent BEFORE INSERT OR UPDATE ON insight.part
    FOR EACH ROW EXECUTE FUNCTION insight.guard_consent();
ALTER TABLE insight.part ENABLE ALWAYS TRIGGER a_consent;

-- At the commit, the parts of an entry are none or add up to the amount of the person's own
-- completed cash withdrawal. The sum is exact, whatever its size.
CREATE FUNCTION insight.check_parts() RETURNS trigger
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    of uuid := CASE WHEN TG_OP = 'DELETE' THEN OLD.entry_id ELSE NEW.entry_id END;
    total numeric;
BEGIN
    SELECT sum(p.amount) INTO total FROM insight.part AS p WHERE p.entry_id = of;
    IF total IS NOT NULL AND NOT EXISTS (
        SELECT 1 FROM insight.entry AS e WHERE e.entry_id = of AND e.kind = 'cash'
            AND e.state <> 1 AND e.amount = total
            AND NOT EXISTS (SELECT 1 FROM insight.part AS p
                WHERE p.entry_id = of AND p.party_id <> e.party_id)) THEN
        RAISE EXCEPTION 'the parts do not give the withdrawal' USING ERRCODE = 'WC003';
    END IF;
    RETURN NULL;
END;
$$;
CREATE CONSTRAINT TRIGGER whole AFTER INSERT OR UPDATE OR DELETE ON insight.part
    DEFERRABLE INITIALLY DEFERRED FOR EACH ROW EXECUTE FUNCTION insight.check_parts();
ALTER TABLE insight.part ENABLE ALWAYS TRIGGER whole;

-- What counts in sums between two days, only under the consent that holds now: completed
-- spending and income, less what refunds and reversals took back (INS-011, INS-017). Refunds
-- reduce the category and day of the original; a reversed refund takes nothing back. A divided
-- withdrawal counts by its parts, reduced from the first part on.
CREATE FUNCTION insight.counted(p_party text, p_from date, p_to date)
RETURNS TABLE (currency text, direction text, category text, receiver_key text, day date,
    amount bigint)
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
WITH base AS (
    SELECT e.entry_id, e.currency, e.direction, e.category, e.receiver_key, e.booked_on,
        e.amount, least(e.amount, coalesce((
            SELECT sum(greatest(u.amount - coalesce((SELECT sum(r.amount) FROM insight.entry AS r
                    WHERE r.party_id = e.party_id AND r.original_entry = u.entry_id
                        AND r.state = 2 AND r.currency = u.currency
                        AND r.direction <> u.direction), 0), 0))
            FROM insight.entry AS u
            WHERE u.party_id = e.party_id AND u.original_entry = e.entry_id AND u.state = 2
                AND u.currency = e.currency AND u.direction <> e.direction), 0))::bigint AS cut
    FROM insight.entry AS e
    JOIN insight.status AS s ON s.party_id = e.party_id AND s.consent_no = e.consent_no
        AND s.state IN ('building', 'ready')
    WHERE e.party_id = p_party AND e.booked_on BETWEEN p_from AND p_to AND e.state = 2
        AND e.kind IN ('plain', 'cash')
), split AS (
    SELECT b.currency, b.direction, b.category, b.receiver_key, b.booked_on,
        b.amount, b.cut, p.category AS part_category, p.amount AS part_amount,
        sum(p.amount) OVER (PARTITION BY b.entry_id ORDER BY p.position) AS upto
    FROM base AS b LEFT JOIN insight.part AS p ON p.entry_id = b.entry_id
)
SELECT x.currency, x.direction, coalesce(x.part_category, x.category), x.receiver_key,
    x.booked_on,
    (CASE WHEN x.part_category IS NULL THEN x.amount - x.cut
        ELSE greatest(x.part_amount - greatest(x.cut - (x.upto - x.part_amount), 0), 0)
    END)::bigint
FROM split AS x
$$;

-- Moves the cursor on, only from where this step began.
CREATE FUNCTION insight.advance(
    p_party text, p_no bigint, p_from text, p_to text, p_complete boolean
) RETURNS boolean
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    UPDATE insight.status SET cursor = p_to, synced_to = transaction_timestamp(),
        state = CASE WHEN p_complete THEN 'ready' ELSE state END
    WHERE party_id = p_party AND consent_no = p_no AND state IN ('building', 'ready')
        AND cursor IS NOT DISTINCT FROM p_from;
    RETURN FOUND;
END;
$$;

CREATE OR REPLACE FUNCTION insight.erase(p_party text) RETURNS boolean
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    PERFORM 1 FROM insight.status AS s
    WHERE s.party_id = p_party AND s.state = 'erasing' FOR NO KEY UPDATE;
    IF NOT FOUND THEN
        RETURN false;
    END IF;
    DELETE FROM insight.request WHERE party_id = p_party;
    DELETE FROM insight.part WHERE party_id = p_party;
    DELETE FROM insight.entry WHERE party_id = p_party;
    DELETE FROM insight.receiver_rule WHERE party_id = p_party;
    UPDATE insight.status SET state = 'off', erase_due_at = NULL, consent_record_id = NULL
    WHERE party_id = p_party;
    RETURN true;
END;
$$;

REVOKE DELETE ON insight.entry, insight.receiver_rule FROM insight_write;
GRANT EXECUTE ON FUNCTION insight.is_category(text), insight.counted(text, date, date)
    TO insight_write, insight_read;
GRANT EXECUTE ON FUNCTION insight.advance(text, bigint, text, text, boolean) TO insight_write;
