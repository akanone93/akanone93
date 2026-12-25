-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- The test area of a partner (MKT-015) and the reports of health (MKT-021). Test money is a
-- number of this table and nothing else: it has no account in the ledger.

CREATE TABLE market.test_customer (
    partner_id text NOT NULL REFERENCES market.partner (id),
    customer_no text NOT NULL CHECK (customer_no ~ '^test-[a-z0-9]{1,20}$'),
    currency text NOT NULL CHECK (currency ~ '^[A-Z]{3}$'),
    balance bigint NOT NULL CHECK (balance >= 0),
    cause_id uuid NOT NULL,
    PRIMARY KEY (partner_id, customer_no)
);
SELECT kit.keep('market.test_customer', 'passing');

-- A key counts in one environment only, and the same key in no other.
CREATE TABLE market.partner_key (
    fingerprint text PRIMARY KEY CHECK (fingerprint ~ '^[0-9a-f]{64}$'),
    partner_id text NOT NULL REFERENCES market.partner (id),
    environment text NOT NULL CHECK (environment IN ('test', 'live')),
    added_at timestamptz NOT NULL DEFAULT date_trunc('milliseconds', transaction_timestamp()),
    last_used_at timestamptz,
    ended_at timestamptz,
    cause_id uuid NOT NULL
);
CREATE INDEX partner_key_partner ON market.partner_key (partner_id, environment);
SELECT kit.keep('market.partner_key', 'state');

CREATE FUNCTION market.guard_key() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF (NEW.fingerprint, NEW.partner_id, NEW.environment, NEW.added_at)
        IS DISTINCT FROM (OLD.fingerprint, OLD.partner_id, OLD.environment, OLD.added_at)
        OR (OLD.ended_at IS NOT NULL AND NEW.ended_at IS DISTINCT FROM OLD.ended_at) THEN
        RAISE EXCEPTION 'a key keeps its place' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard BEFORE UPDATE ON market.partner_key
    FOR EACH ROW EXECUTE FUNCTION market.guard_key();
ALTER TABLE market.partner_key ENABLE ALWAYS TRIGGER guard;

CREATE TABLE market.health_report (
    report_id text PRIMARY KEY CHECK (report_id ~ '^[A-Za-z0-9_.:/-]{1,100}$'),
    mini_app_id text NOT NULL REFERENCES market.mini_app (id),
    calls bigint NOT NULL CHECK (calls BETWEEN 0 AND 1000000000),
    errors bigint NOT NULL CHECK (errors BETWEEN 0 AND calls),
    complaints bigint NOT NULL CHECK (complaints BETWEEN 0 AND 1000000),
    received_at timestamptz NOT NULL,
    cause_id uuid NOT NULL
);
CREATE INDEX health_report_time ON market.health_report (mini_app_id, received_at);
SELECT kit.keep('market.health_report', 'history');

-- The time of a report is that of the database, whatever the sender says.
CREATE FUNCTION market.stamp_report() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    NEW.received_at := date_trunc('milliseconds', transaction_timestamp());
    RETURN NEW;
END;
$$;
CREATE TRIGGER stamp BEFORE INSERT ON market.health_report
    FOR EACH ROW EXECUTE FUNCTION market.stamp_report();
ALTER TABLE market.health_report ENABLE ALWAYS TRIGGER stamp;
