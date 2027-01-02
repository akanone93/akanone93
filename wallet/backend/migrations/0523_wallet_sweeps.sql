-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- A round of a sweep passes by the wallets that a stop order holds (WAL-036). Without it one
-- stopped wallet would undo every round, and no other wallet would be swept as long as it stands.
DROP FUNCTION wallet.sweep_pending(interval, integer);
DROP FUNCTION wallet.sweep_dormant(integer, integer);
DROP FUNCTION wallet.sweep_unclaimed(integer, integer);

CREATE FUNCTION wallet.sweep_pending(p_max_age interval, p_most integer, p_skip uuid[])
RETURNS TABLE (wallet_id uuid, account_id uuid, owner_ref text)
LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    WITH due AS (SELECT w.id FROM wallet.wallet AS w WHERE w.state = 'pending'
        AND w.opened_at + p_max_age <= clock_timestamp() AND w.id <> ALL (p_skip)
        ORDER BY w.opened_at LIMIT p_most FOR UPDATE SKIP LOCKED)
    UPDATE wallet.wallet AS w SET state = 'closed', closed_at = clock_timestamp(),
        etag = w.etag + 1 FROM due WHERE w.id = due.id
    RETURNING w.id, w.account_id, w.owner_ref;
$$;

CREATE FUNCTION wallet.sweep_dormant(p_months integer, p_most integer, p_skip uuid[])
RETURNS TABLE (wallet_id uuid, owner_ref text, dormant_on text)
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
#variable_conflict use_column
DECLARE
    until date := (current_date - make_interval(months => p_months))::date;
    picked uuid[];
BEGIN
    IF p_months < 3 OR p_months > 36 THEN
        RAISE EXCEPTION 'outside the range' USING ERRCODE = 'check_violation';
    END IF;
    picked := ARRAY(SELECT a.wallet_id FROM wallet.activity AS a
        JOIN wallet.wallet AS w ON w.id = a.wallet_id
        WHERE a.dormant_on IS NULL AND a.acted_on <= until AND w.state = 'active'
            AND a.wallet_id <> ALL (p_skip)
        ORDER BY a.acted_on, a.wallet_id LIMIT p_most);
    PERFORM FROM wallet.wallet AS w WHERE w.id = ANY (picked) ORDER BY w.id FOR UPDATE;
    RETURN QUERY
    WITH done AS (
        UPDATE wallet.activity AS a SET dormant_on = current_date FROM wallet.wallet AS w
            WHERE a.wallet_id = ANY (picked) AND w.id = a.wallet_id AND w.state = 'active'
                AND a.dormant_on IS NULL AND a.acted_on <= until
            RETURNING a.wallet_id, w.owner_ref, a.dormant_on
    ), stamped AS (
        UPDATE wallet.wallet AS w SET etag = w.etag + 1 FROM done AS d WHERE w.id = d.wallet_id
    )
    SELECT d.wallet_id, d.owner_ref, d.dormant_on::text FROM done AS d ORDER BY d.wallet_id;
END;
$$;

CREATE FUNCTION wallet.sweep_unclaimed(p_years integer, p_most integer, p_skip uuid[])
RETURNS TABLE (item uuid, wallet uuid, currency text, amount bigint)
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
#variable_conflict use_column
DECLARE
    until date;
    picked uuid[];
BEGIN
    IF p_years NOT BETWEEN 1 AND 30 THEN
        RAISE EXCEPTION 'outside the range' USING ERRCODE = 'check_violation';
    END IF;
    until := (current_date - make_interval(years => p_years))::date;
    picked := ARRAY(SELECT a.wallet_id FROM wallet.activity AS a
        JOIN wallet.wallet AS w ON w.id = a.wallet_id
        CROSS JOIN LATERAL ledger.balance_now(w.account_id) AS n
        WHERE a.dormant_on <= until AND w.state = 'active' AND w.owner_ref LIKE 'pty\_%'
            AND a.wallet_id <> ALL (p_skip) AND n.booked > 0 AND n.held = 0
            AND NOT EXISTS (SELECT FROM wallet.unclaimed AS u WHERE u.wallet_id = w.id
                AND u.state NOT IN ('paid', 'withdrawn') AND u.owner_back_on IS NULL)
            AND NOT EXISTS (SELECT FROM wallet.gone AS g WHERE g.party_id = w.owner_ref)
            AND NOT EXISTS (SELECT FROM wallet.restriction AS r WHERE r.wallet_id = w.id
                AND r.state = 'active' AND r.side IN ('outgoing', 'both', 'amount')
                AND (r.ends_at IS NULL OR r.ends_at > clock_timestamp()))
        ORDER BY a.dormant_on, a.wallet_id LIMIT p_most);
    PERFORM FROM wallet.wallet AS w WHERE w.id = ANY (picked) ORDER BY w.id FOR UPDATE;
    RETURN QUERY
    INSERT INTO wallet.unclaimed (wallet_id, party_id, currency, amount, state)
    SELECT w.id, w.owner_ref, w.currency, n.booked, 'due' FROM wallet.wallet AS w
        JOIN wallet.activity AS a ON a.wallet_id = w.id
        CROSS JOIN LATERAL ledger.balance_now(w.account_id) AS n
        WHERE w.id = ANY (picked) AND w.state = 'active' AND a.dormant_on <= until
            AND n.booked > 0 AND n.held = 0
        ORDER BY w.id
    ON CONFLICT DO NOTHING
    RETURNING id, wallet_id, currency, amount;
END;
$$;

REVOKE EXECUTE ON ALL FUNCTIONS IN SCHEMA wallet FROM PUBLIC;
GRANT EXECUTE ON FUNCTION
    wallet.sweep_pending(interval, integer, uuid[]),
    wallet.sweep_dormant(integer, integer, uuid[]),
    wallet.sweep_unclaimed(integer, integer, uuid[])
TO wallet_write;
