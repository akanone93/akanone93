-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- Protection against slow and failing systems (connectors.md §3.3, §4.4): the breaker of each
-- operation and the stop orders in force. A stop order is only added, never changed.

CREATE TABLE connector.breaker (
    cause_id uuid NOT NULL,
    connector_id text NOT NULL REFERENCES connector.registration,
    operation text NOT NULL,
    state text NOT NULL DEFAULT 'passing' CHECK (state IN ('passing', 'blocking', 'probing')),
    since timestamptz NOT NULL,
    next_probe_at timestamptz,
    pause_ms bigint NOT NULL DEFAULT 0,
    good integer NOT NULL DEFAULT 0,
    PRIMARY KEY (connector_id, operation)
);
CREATE FUNCTION connector.guard_breaker() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF NEW.state <> OLD.state AND (OLD.state, NEW.state) NOT IN (('passing', 'blocking'),
        ('blocking', 'probing'), ('probing', 'passing'), ('probing', 'blocking')) THEN
        RAISE EXCEPTION 'this change of a breaker is not drawn' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard BEFORE UPDATE ON connector.breaker
    FOR EACH ROW EXECUTE FUNCTION connector.guard_breaker();
SELECT kit.keep('connector.breaker', 'state');

CREATE TABLE connector.stop (
    cause_id uuid NOT NULL,
    number bigint PRIMARY KEY CHECK (number >= 0),
    scope text NOT NULL,
    until timestamptz
);
CREATE INDEX stop_scope ON connector.stop (scope);
SELECT kit.keep('connector.stop', 'history');
