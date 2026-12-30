-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- Checks of documents are counted for each network address (ACC-044): the times of those of the
-- last minute, so that no minute that begins anew admits twice as many. Without an address all
-- share one row, whose address is empty.
DROP FUNCTION accounts.count_verification(integer);
DROP TABLE accounts.verify_count;

CREATE TABLE accounts.verify_address (
    -- The keyed hash of the module over that of the edge; the address itself is nowhere.
    address text PRIMARY KEY CHECK (address ~ '^([0-9a-f]{64})?$'),
    times timestamptz[] NOT NULL CHECK (cardinality(times) BETWEEN 1 AND 300),
    latest timestamptz NOT NULL,
    cause_id uuid NOT NULL
);
SELECT kit.keep('accounts.verify_address', 'passing');
CREATE INDEX verify_address_latest ON accounts.verify_address (latest);

CREATE FUNCTION accounts.count_verification(p_address text, p_limit integer) RETURNS boolean
LANGUAGE plpgsql SECURITY INVOKER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    v_now timestamptz;
    v_times timestamptz[];
BEGIN
    PERFORM pg_advisory_xact_lock(hashtextextended('accounts.verify:' || p_address, 0));
    v_now := clock_timestamp();
    DELETE FROM accounts.verify_address AS a WHERE a.address IN (
        SELECT o.address FROM accounts.verify_address AS o
        WHERE o.latest < v_now - interval '1 minute' AND o.address <> p_address
        ORDER BY o.latest LIMIT 20 FOR UPDATE SKIP LOCKED);
    SELECT array_agg(t.at ORDER BY t.at) INTO v_times
    FROM accounts.verify_address AS a, unnest(a.times) AS t (at)
    WHERE a.address = p_address AND t.at > v_now - interval '1 minute';
    IF coalesce(cardinality(v_times), 0) >= least(p_limit, 300) THEN
        RETURN false;
    END IF;
    INSERT INTO accounts.verify_address AS a (address, times, latest)
    VALUES (p_address, array_append(v_times, v_now), v_now)
    ON CONFLICT (address) DO UPDATE SET times = excluded.times, latest = excluded.latest;
    RETURN true;
END;
$$;
REVOKE EXECUTE ON FUNCTION accounts.count_verification(text, integer) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION accounts.count_verification(text, integer) TO accounts_write;
