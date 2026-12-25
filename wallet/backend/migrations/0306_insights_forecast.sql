-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
-- Forecasts and warnings (INS-042 to INS-046): one stored forecast for each account and day, the
-- real balance kept beside it, and at most one warning for an account in seven days.

CREATE TABLE insight.forecast (
    party_id text NOT NULL,
    account_id text NOT NULL CHECK (account_id ~ '^[a-z]{2,8}_[0-9a-z]{26}$'),
    made_on date NOT NULL,
    consent_no bigint NOT NULL,
    currency text NOT NULL CHECK (currency ~ '^[A-Z]{3}$'),
    made_at text NOT NULL CHECK (made_at ~ '^[0-9T:.Z-]{20,30}$'),
    incomplete boolean NOT NULL,
    expected bigint[] NOT NULL CHECK (cardinality(expected) = 30),
    low bigint[] NOT NULL CHECK (cardinality(low) = 30),
    high bigint[] NOT NULL CHECK (cardinality(high) = 30),
    actual_7 bigint,
    actual_30 bigint,
    cause_id uuid NOT NULL,
    PRIMARY KEY (party_id, account_id, made_on)
);
CREATE INDEX forecast_made ON insight.forecast (made_on);
SELECT kit.keep('insight.forecast', 'passing');
CREATE TRIGGER a_consent BEFORE INSERT OR UPDATE ON insight.forecast
    FOR EACH ROW EXECUTE FUNCTION insight.guard_consent();
ALTER TABLE insight.forecast ENABLE ALWAYS TRIGGER a_consent;

CREATE TABLE insight.warning (
    party_id text NOT NULL,
    account_id text NOT NULL,
    sent_on date NOT NULL,
    for_date date NOT NULL,
    consent_no bigint NOT NULL,
    cause_id uuid NOT NULL,
    PRIMARY KEY (party_id, account_id, sent_on),
    CONSTRAINT two_days_ahead CHECK (for_date >= sent_on + 2)
);
SELECT kit.keep('insight.warning', 'passing');
CREATE TRIGGER a_consent BEFORE INSERT OR UPDATE ON insight.warning
    FOR EACH ROW EXECUTE FUNCTION insight.guard_consent();
ALTER TABLE insight.warning ENABLE ALWAYS TRIGGER a_consent;

-- Runs after a_consent, which holds the person's status.
CREATE FUNCTION insight.guard_warning() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF EXISTS (SELECT 1 FROM insight.warning AS w
        WHERE w.party_id = NEW.party_id AND w.account_id = NEW.account_id
            AND w.sent_on > NEW.sent_on - 7 AND w.sent_on < NEW.sent_on + 7) THEN
        RAISE EXCEPTION 'one warning for an account in seven days' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER b_guard BEFORE INSERT ON insight.warning
    FOR EACH ROW EXECUTE FUNCTION insight.guard_warning();
ALTER TABLE insight.warning ENABLE ALWAYS TRIGGER b_guard;

-- Forecasts older than their last comparison. The role cannot delete itself.
CREATE FUNCTION insight.drop_forecasts(p_party text, p_today date) RETURNS void
LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
-- The day of the database bounds the day of the caller: no invented day deletes young rows.
DELETE FROM insight.forecast WHERE party_id = p_party
    AND made_on < least(p_today, (transaction_timestamp() AT TIME ZONE 'UTC')::date + 1) - 45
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
    DELETE FROM insight.forecast WHERE party_id = p_party;
    DELETE FROM insight.warning WHERE party_id = p_party;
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

REVOKE DELETE ON insight.forecast, insight.warning FROM insight_write;
REVOKE UPDATE ON insight.warning FROM insight_write;
GRANT EXECUTE ON FUNCTION insight.drop_forecasts(text, date) TO insight_write;
