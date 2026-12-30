-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- Findings, stop orders and what the comparisons read (SAF-014, SAF-020 to 022, SAF-030 to 036).
CREATE TABLE watch.finding (
    id bigserial PRIMARY KEY,
    kind text NOT NULL,
    subject text NOT NULL,
    found_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    UNIQUE (kind, subject)
);

CREATE TABLE watch.stop_order (
    n bigint PRIMARY KEY,
    action text NOT NULL CHECK (action IN ('stop', 'lift')),
    scope text NOT NULL,
    reason text NOT NULL,
    by text NOT NULL,
    of_n bigint REFERENCES watch.stop_order (n),
    first_signer text,
    second_signer text,
    statement text NOT NULL,
    ordered_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    -- Nobody lifts alone, and software lifts nothing (SAF-033).
    CONSTRAINT lift_has_two CHECK (action <> 'lift' OR (
        of_n IS NOT NULL AND by <> 'software' AND first_signer IS NOT NULL
        AND second_signer IS NOT NULL AND first_signer <> second_signer))
);
CREATE INDEX stop_scope ON watch.stop_order (scope);
CREATE INDEX stop_recent ON watch.stop_order (by, ordered_at);

-- Numbers rise without gaps (PRF-010), and a lift waits for the time set (SAF-033).
CREATE FUNCTION watch.stop_in_order() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    IF NEW.n IS DISTINCT FROM (SELECT coalesce(max(n), 0) + 1 FROM watch.stop_order)
    THEN RAISE EXCEPTION 'order numbers have no gaps' USING ERRCODE = 'check_violation';
    END IF;
    IF NEW.action = 'lift' AND NOT EXISTS (
        SELECT 1 FROM watch.stop_order s WHERE s.n = NEW.of_n AND s.action = 'stop' AND s.scope = NEW.scope
          AND s.ordered_at + (SELECT value FROM watch.setting WHERE name = 'lift_wait_ms') * interval '1 ms'
              <= clock_timestamp())
    THEN RAISE EXCEPTION 'the lift is too early or lifts nothing' USING ERRCODE = 'check_violation';
    END IF;
    RETURN NEW;
END $$;
CREATE TRIGGER stop_in_order BEFORE INSERT ON watch.stop_order
    FOR EACH ROW EXECUTE FUNCTION watch.stop_in_order();
INSERT INTO watch.setting VALUES ('lift_wait_ms', 1800000);

CREATE TABLE watch.confirmation (
    n bigint NOT NULL REFERENCES watch.stop_order (n),
    part text NOT NULL,
    PRIMARY KEY (n, part)
);

CREATE TABLE watch.record (
    stream text NOT NULL,
    seq bigint NOT NULL,
    part text NOT NULL,
    kind text NOT NULL,
    op text NOT NULL,
    peer text NOT NULL,
    build text NOT NULL,
    at_ms bigint NOT NULL,
    PRIMARY KEY (stream, seq)
);
CREATE INDEX record_call ON watch.record (kind, op, part, peer);
-- What is allowed, set at the installation: the program reads it and cannot widen it.
CREATE TABLE watch.may_call (caller text, op text, peer text, PRIMARY KEY (caller, op, peer));
CREATE TABLE watch.may_change (part text, table_name text, PRIMARY KEY (part, table_name));
CREATE TABLE watch.release (build text PRIMARY KEY);
CREATE TABLE watch.catalogue (database text, fingerprint bytea, PRIMARY KEY (database, fingerprint));

GRANT SELECT ON watch.finding, watch.stop_order, watch.confirmation, watch.record,
    watch.may_call, watch.may_change, watch.release, watch.catalogue TO wallet_watch;
GRANT INSERT ON watch.finding, watch.stop_order, watch.confirmation, watch.record TO wallet_watch;
GRANT USAGE ON SEQUENCE watch.finding_id_seq TO wallet_watch;
