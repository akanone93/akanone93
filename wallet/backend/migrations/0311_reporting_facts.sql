-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- Read models. A record holds the newest state of one thing of an owner module, so that an
-- event that comes twice or late changes nothing (RPT-007).

CREATE TABLE reporting.fact (
    data_set text NOT NULL CHECK (data_set ~ '^[a-z][a-z0-9_]{0,63}$'),
    record_key text NOT NULL CHECK (length(record_key) BETWEEN 1 AND 100),
    version bigint NOT NULL CHECK (version > 0),
    business_date date NOT NULL,
    category text NOT NULL CHECK (category ~ '^[a-z0-9_]{1,64}$'),
    currency text NOT NULL CHECK (currency ~ '^[A-Z]{3}$'),
    amount bigint NOT NULL,
    cause_id uuid NOT NULL,
    PRIMARY KEY (data_set, record_key)
);
CREATE INDEX fact_by_day ON reporting.fact (data_set, business_date, category, currency);

-- A record only moves forward, whoever writes.
CREATE FUNCTION reporting.guard_fact() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF TG_OP = 'DELETE' OR NEW.data_set <> OLD.data_set OR NEW.record_key <> OLD.record_key
        OR NEW.version <= OLD.version THEN
        RAISE EXCEPTION 'a record only moves forward' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END $$;
CREATE TRIGGER fact_forward BEFORE UPDATE OR DELETE ON reporting.fact
    FOR EACH ROW EXECUTE FUNCTION reporting.guard_fact();

SELECT kit.keep('reporting.fact', 'state');
