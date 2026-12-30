-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- A key for which "no decision" was answered never reads a decision (RSK-002).
CREATE TABLE risk.expired_key (
    cause_id uuid NOT NULL,
    caller text NOT NULL, operation text NOT NULL, key uuid NOT NULL,
    PRIMARY KEY (caller, operation, key)
);
SELECT kit.keep('risk.expired_key', 'history');

CREATE FUNCTION risk.expire_key(p_caller text, p_operation text, p_key uuid) RETURNS void
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    PERFORM pg_advisory_xact_lock(7371, hashtext(p_caller || ' ' || p_operation || ' ' || p_key));
    INSERT INTO risk.expired_key (caller, operation, key)
    VALUES (p_caller, p_operation, p_key) ON CONFLICT DO NOTHING;
END;
$$;

CREATE OR REPLACE FUNCTION risk.take_key(
    p_caller text, p_operation text, p_key uuid, p_content text,
    OUT outcome text, OUT first_answer text
) LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    found risk.request;
BEGIN
    PERFORM pg_advisory_xact_lock(7371, hashtext(p_caller || ' ' || p_operation || ' ' || p_key));
    IF EXISTS (SELECT 1 FROM risk.expired_key AS e
        WHERE e.caller = p_caller AND e.operation = p_operation AND e.key = p_key) THEN
        outcome := 'EXPIRED';
        RETURN;
    END IF;
    SELECT r.* INTO found FROM risk.request AS r
    WHERE r.caller = p_caller AND r.operation = p_operation AND r.key = p_key;
    outcome := CASE WHEN found.key IS NULL THEN 'NEW'
        WHEN found.content = p_content THEN 'SAME' ELSE 'KEY_REUSED' END;
    first_answer := CASE outcome WHEN 'SAME' THEN found.answer END;
END;
$$;

-- What the connector fraud_monitoring has not accepted yet (RSK-051).
CREATE TABLE risk.report (
    cause_id uuid NOT NULL,
    decision_id uuid PRIMARY KEY,
    body text NOT NULL,
    accepted boolean NOT NULL DEFAULT false
);
CREATE INDEX report_open ON risk.report (decision_id) WHERE NOT accepted;
SELECT kit.keep('risk.report', 'state');

-- Owners who were told that their list entry ends (RSK-040).
CREATE TABLE risk.notice (
    cause_id uuid NOT NULL,
    entry_id uuid PRIMARY KEY REFERENCES risk.list_entry (id)
);
SELECT kit.keep('risk.notice', 'history');
CREATE INDEX list_entry_ending ON risk.list_entry (expires_at) WHERE state <> 'ended';

CREATE TABLE risk.daily (
    cause_id uuid NOT NULL,
    name text NOT NULL, day date NOT NULL,
    PRIMARY KEY (name, day)
);
SELECT kit.keep('risk.daily', 'history');

CREATE FUNCTION risk.once_per_day(p_name text, p_zone integer) RETURNS boolean
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    INSERT INTO risk.daily (name, day)
    VALUES (p_name,
        ((transaction_timestamp() + make_interval(secs => p_zone)) AT TIME ZONE 'UTC')::date)
    ON CONFLICT DO NOTHING;
    RETURN FOUND;
END;
$$;

-- Recalculates a sample of signals from the entries and counts the buckets that differ
-- (RSK-014). One statement, so both sides are seen at one moment.
CREATE FUNCTION risk.check_signals(p_sample integer, p_zone integer) RETURNS bigint
LANGUAGE sql STABLE SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    WITH picked AS (
        SELECT s.code, s.key FROM (SELECT DISTINCT code, key FROM risk.signal_entry) AS s
        ORDER BY md5(s.code || s.key || current_date::text) LIMIT p_sample
    ), grains AS (
        SELECT g.grain FROM (VALUES (60), (900), (86400)) AS g (grain)
    ), expected AS (
        SELECT e.code, e.key, g.grain,
            risk.bucket_start(e.at, g.grain, p_zone) AS start,
            sum(e.sign) AS n, sum(e.sign * e.amount) AS amount
        FROM picked AS p
        JOIN risk.signal_entry AS e ON e.code = p.code AND e.key = p.key
        CROSS JOIN grains AS g
        GROUP BY 1, 2, 3, 4
    ), held AS (
        SELECT u.code, u.key, u.grain, u.start, sum(u.n) AS n, sum(u.amount) AS amount
        FROM (
            SELECT b.code, b.key, b.grain, b.start, b.n, b.amount
            FROM picked AS p JOIN risk.bucket AS b ON b.code = p.code AND b.key = p.key
            UNION ALL
            SELECT q.code, q.key, g.grain, risk.bucket_start(q.at, g.grain, p_zone),
                q.n, q.amount
            FROM picked AS p JOIN risk.pending AS q ON q.code = p.code AND q.key = p.key
            CROSS JOIN grains AS g
        ) AS u GROUP BY 1, 2, 3, 4
    )
    SELECT count(*) FROM expected AS x FULL JOIN held AS h USING (code, key, grain, start)
    WHERE coalesce(x.n, 0) <> coalesce(h.n, 0) OR coalesce(x.amount, 0) <> coalesce(h.amount, 0);
$$;

GRANT EXECUTE ON FUNCTION risk.take_key(text, text, uuid, text),
    risk.expire_key(text, text, uuid), risk.once_per_day(text, integer),
    risk.check_signals(integer, integer)
TO risk_write;
GRANT EXECUTE ON FUNCTION risk.check_signals(integer, integer) TO risk_read;
