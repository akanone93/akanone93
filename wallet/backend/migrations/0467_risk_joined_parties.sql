-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- Two parties turned out to be one person (risk.md §19): what is known of the second one counts
-- for the one that stays, so that nobody loses a history by a merger. A repeat adds nothing, and
-- what was taken back stays taken back. Nothing is removed from the second one.
CREATE FUNCTION risk.join_party(p_gone text, p_stays text) RETURNS bigint
LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    WITH known AS MATERIALIZED (
        SELECT e.source, e.code, e.at, e.amount, e.value
        FROM unnest(ARRAY['out', 'out_new_payees', 'in', 'payee_reports', 'near_approval',
            'cash', 'cash_near', 'cash_outlets', 'sign_in_failures']) AS c (code)
        JOIN risk.signal_entry AS e ON e.code = c.code AND e.key = p_gone
        WHERE p_gone <> p_stays AND e.sign = 1
            AND e.at > transaction_timestamp() - interval '91 days'
            AND NOT EXISTS (SELECT FROM risk.signal_entry AS b
                WHERE b.source = e.source AND b.code = e.code AND b.key = e.key AND b.sign = -1)
    ), added AS MATERIALIZED (
        SELECT risk.add_entry(k.source, k.code, p_stays, k.at, k.amount, k.value) FROM known AS k
    ), marked AS MATERIALIZED (
        -- The latest time of what happens again, the first time of what began once.
        SELECT risk.set_mark(p_stays, m.name, m.at, m.detail,
            m.name NOT IN ('security', 'limit_raise'))
        FROM risk.mark AS m WHERE m.subject = p_gone AND p_gone <> p_stays
    )
    SELECT (SELECT count(*) FROM added) + (SELECT count(*) FROM marked);
$$;
REVOKE EXECUTE ON FUNCTION risk.join_party(text, text) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION risk.join_party(text, text) TO risk_write;
