-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- What the resolution pack takes from the closing balances of a closed day (WAL-093). A closed
-- day never changes, so the parts of one pack fit together however long it takes to read them.

-- The accounts of the chart whose money belongs to others (document §4.3, Required).
CREATE FUNCTION wallet.claim_codes() RETURNS text[]
LANGUAGE sql IMMUTABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT '{2000,2010,2020,2030,2050,2100,2110,2200,2210,2220,2300,2600}'::text[];
$$;

-- The balance of an account at the end of a day, as `wallet.prove` counts it.
CREATE FUNCTION wallet.closing(p_account uuid, p_normal_side text, p_day date)
RETURNS bigint LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT greatest(coalesce((SELECT CASE p_normal_side
            WHEN 'debit' THEN b.booked_debit - b.booked_credit
            ELSE b.booked_credit - b.booked_debit END
        FROM ledger.day_balance AS b
        WHERE b.account_id = p_account AND b.business_date <= p_day
        ORDER BY b.business_date DESC LIMIT 1), 0), 0);
$$;
REVOKE EXECUTE ON FUNCTION wallet.closing(uuid, text, date) FROM PUBLIC;

-- The claims of the next owners of wallets after `p_after`, by ID, with the other holders of
-- their joint wallets. Owners without money are listed with zero, so that the list never seems to
-- end early.
CREATE FUNCTION wallet.pack_claims(p_currency text, p_day date, p_after text, p_most integer)
RETURNS TABLE (owner_ref text, amount bigint, holders text)
LANGUAGE sql STABLE SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    SELECT o.owner_ref, coalesce(sum(wallet.closing(a.id, a.normal_side, p_day)), 0)::bigint,
        coalesce((SELECT string_agg(DISTINCT h.party_id, ' ' ORDER BY h.party_id)
            FROM wallet.wallet AS j JOIN wallet.holder AS h ON h.wallet_id = j.id
            WHERE j.owner_ref = o.owner_ref AND j.purpose = 'joint' AND j.currency = p_currency
                AND h.state = 'active' AND h.party_id <> o.owner_ref), '')
    FROM (SELECT DISTINCT x.owner_ref FROM wallet.wallet AS x
        WHERE x.owner_ref > p_after ORDER BY x.owner_ref
        LIMIT least(greatest(p_most, 1), 1000)) AS o
    JOIN wallet.wallet AS w ON w.owner_ref = o.owner_ref
    LEFT JOIN ledger.account AS a ON a.id = w.account_id AND a.currency = p_currency
        AND a.code = ANY (wallet.claim_codes())
    GROUP BY o.owner_ref ORDER BY o.owner_ref;
$$;
REVOKE EXECUTE ON FUNCTION wallet.pack_claims(text, date, text, integer) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION wallet.pack_claims(text, date, text, integer) TO wallet_read;

-- The claims of the next owners after `p_after` whose account is no wallet, such as a savings
-- goal or a merchant's reserve.
CREATE FUNCTION wallet.pack_others(p_currency text, p_day date, p_after text, p_most integer)
RETURNS TABLE (owner_ref text, amount bigint, holders text)
LANGUAGE sql STABLE SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    SELECT a.owner_ref, sum(wallet.closing(a.id, a.normal_side, p_day))::bigint, ''::text
    FROM ledger.account AS a
    WHERE a.owner_ref > p_after AND a.currency = p_currency
        AND a.code = ANY (wallet.claim_codes())
        AND NOT EXISTS (SELECT FROM wallet.wallet AS w WHERE w.account_id = a.id)
    GROUP BY a.owner_ref ORDER BY a.owner_ref LIMIT least(greatest(p_most, 1), 1000);
$$;
REVOKE EXECUTE ON FUNCTION wallet.pack_others(text, date, text, integer) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION wallet.pack_others(text, date, text, integer) TO wallet_read;

-- Per account code: money of accounts without an owner, which belongs to customers together,
-- and money on its way in or out.
CREATE FUNCTION wallet.pack_shared(p_currency text, p_day date)
RETURNS TABLE (kind text, code text, amount bigint)
LANGUAGE sql STABLE SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    SELECT c.kind, a.code, sum(wallet.closing(a.id, a.normal_side, p_day))::bigint
    FROM ledger.account AS a
    JOIN (SELECT 'claim' AS kind, unnest(wallet.claim_codes()) AS code
        UNION ALL SELECT 'in', unnest('{1100,1110,1120,1200}'::text[])
        UNION ALL SELECT 'out', unnest('{2400,2410,2420,2500,2510,2900}'::text[])
        ) AS c ON c.code = a.code
    WHERE a.currency = p_currency AND (c.kind <> 'claim' OR (a.owner_ref IS NULL
        AND NOT EXISTS (SELECT FROM wallet.wallet AS w WHERE w.account_id = a.id)))
    GROUP BY c.kind, a.code ORDER BY c.kind, a.code;
$$;
REVOKE EXECUTE ON FUNCTION wallet.pack_shared(text, date) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION wallet.pack_shared(text, date) TO wallet_read;
REVOKE EXECUTE ON FUNCTION wallet.claim_codes() FROM PUBLIC;
