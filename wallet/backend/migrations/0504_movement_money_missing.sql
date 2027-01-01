-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- support.md SUP-071: a movement that ended without success opens a case only if money of the
-- payer is really gone. The state alone does not say it: a failed movement frees its hold in the
-- same transaction. So the ledger is asked: a hold that still stands, or a booking that no
-- other booking of the same movement has taken back. An expired claim is not asked about: its
-- rule may keep the charge.

CREATE FUNCTION movement.money_missing(p_id uuid) RETURNS boolean
LANGUAGE sql STABLE SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    SELECT m.state IN ('refused', 'failed', 'cancelled') AND (
        EXISTS (SELECT FROM ledger.hold AS h WHERE h.id = m.hold_id AND h.state = 'active')
        OR EXISTS (SELECT l.account_id FROM ledger.journal AS j
            JOIN ledger.line AS l ON l.journal_id = j.id
            WHERE j.movement_id = m.id GROUP BY l.account_id
            HAVING sum(CASE l.side WHEN 'debit' THEN l.amount ELSE -l.amount END) <> 0))
    FROM movement.movement AS m WHERE m.id = p_id
$$;
COMMENT ON FUNCTION movement.money_missing(uuid) IS
    'Whether a movement without success still holds or has taken money of its payer.';
REVOKE EXECUTE ON FUNCTION movement.money_missing(uuid) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION movement.money_missing(uuid) TO movement_read, movement_write;
