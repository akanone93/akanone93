-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
-- Recurring payments (INS-040, INS-041) and the account of an entry, which the forecast of one
-- account needs. A dismissed payment is never touched again, and a usual amount rises only with
-- a later payment, so one payment warns once.

ALTER TABLE insight.entry ADD COLUMN account_id text
    CHECK (account_id ~ '^[a-z]{2,8}_[0-9a-z]{26}$');
CREATE INDEX entry_account ON insight.entry (party_id, account_id, booked_on);

DROP FUNCTION insight.counted(text, date, date);
CREATE FUNCTION insight.counted(p_party text, p_from date, p_to date)
RETURNS TABLE (currency text, direction text, category text, receiver_key text, day date,
    amount bigint, account_id text)
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
WITH base AS (
    SELECT e.entry_id, e.currency, e.direction, e.category, e.receiver_key, e.booked_on,
        e.account_id, e.amount, least(e.amount, coalesce((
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
    SELECT b.currency, b.direction, b.category, b.receiver_key, b.booked_on, b.account_id,
        b.amount, b.cut, p.category AS part_category, p.amount AS part_amount,
        sum(p.amount) OVER (PARTITION BY b.entry_id ORDER BY p.position) AS upto
    FROM base AS b LEFT JOIN insight.part AS p ON p.entry_id = b.entry_id
)
SELECT x.currency, x.direction, coalesce(x.part_category, x.category), x.receiver_key,
    x.booked_on,
    (CASE WHEN x.part_category IS NULL THEN x.amount - x.cut
        ELSE greatest(x.part_amount - greatest(x.cut - (x.upto - x.part_amount), 0), 0)
    END)::bigint, x.account_id
FROM split AS x
$$;

CREATE TABLE insight.recurring (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    party_id text NOT NULL,
    consent_no bigint NOT NULL,
    receiver_key text NOT NULL
        CHECK (receiver_key ~ '^(pty_[0-9a-z]{26}|h\.[0-9a-f]{64})$'),
    currency text NOT NULL CHECK (currency ~ '^[A-Z]{3}$'),
    every text NOT NULL CHECK (every IN ('week', 'month', 'year')),
    account_id text,
    usual_amount bigint NOT NULL CHECK (usual_amount > 0),
    last_date date NOT NULL,
    next_date date NOT NULL CHECK (next_date > last_date),
    state text NOT NULL CHECK (state IN ('detected', 'confirmed', 'dismissed', 'stopped')),
    cause_id uuid NOT NULL,
    UNIQUE (party_id, receiver_key, currency, every)
);
SELECT kit.keep('insight.recurring', 'passing');
CREATE TRIGGER a_consent BEFORE INSERT OR UPDATE ON insight.recurring
    FOR EACH ROW EXECUTE FUNCTION insight.guard_consent();
ALTER TABLE insight.recurring ENABLE ALWAYS TRIGGER a_consent;

CREATE FUNCTION insight.guard_recurring() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF TG_OP = 'INSERT' THEN
        IF NEW.state <> 'detected' THEN
            RAISE EXCEPTION 'a recurring payment begins as detected' USING ERRCODE = 'WC003';
        END IF;
    ELSIF OLD.state = 'dismissed' THEN
        RAISE EXCEPTION 'a dismissed payment stays dismissed' USING ERRCODE = 'WC003';
    ELSIF NEW.id <> OLD.id OR NEW.receiver_key <> OLD.receiver_key
        OR NEW.currency <> OLD.currency OR NEW.every <> OLD.every
        OR NEW.last_date < OLD.last_date
        OR (NEW.usual_amount > OLD.usual_amount AND NEW.last_date <= OLD.last_date)
        OR (NEW.state <> OLD.state AND (OLD.state, NEW.state) NOT IN (
            ('detected', 'confirmed'), ('detected', 'dismissed'), ('detected', 'stopped'),
            ('confirmed', 'stopped'), ('stopped', 'detected'))) THEN
        RAISE EXCEPTION 'a recurring payment does not change in this way'
            USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER b_guard BEFORE INSERT OR UPDATE ON insight.recurring
    FOR EACH ROW EXECUTE FUNCTION insight.guard_recurring();
ALTER TABLE insight.recurring ENABLE ALWAYS TRIGGER b_guard;

CREATE OR REPLACE FUNCTION insight.erase(p_party text) RETURNS boolean
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    PERFORM 1 FROM insight.status AS s
    WHERE s.party_id = p_party AND s.state = 'erasing' FOR NO KEY UPDATE;
    IF NOT FOUND THEN
        RETURN false;
    END IF;
    DELETE FROM insight.request WHERE party_id = p_party;
    DELETE FROM insight.recurring WHERE party_id = p_party;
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

REVOKE DELETE ON insight.recurring FROM insight_write;
GRANT EXECUTE ON FUNCTION insight.counted(text, date, date) TO insight_write, insight_read;
