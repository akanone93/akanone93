-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- The period in which amounts are shown in the old and the new currency (WAL-092).

CREATE TABLE wallet.dual_period (
    from_currency text PRIMARY KEY REFERENCES wallet.replacement (from_currency),
    starts_on date NOT NULL,
    ends_on date NOT NULL,
    cause_id uuid NOT NULL,
    CHECK (starts_on <= ends_on)
);
SELECT kit.keep('wallet.dual_period', 'history');

-- Outcomes: done, same, other (other days than before, or no such replacement).
CREATE FUNCTION wallet.fix_period(p_from text, p_starts date, p_ends date) RETURNS text
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF NOT EXISTS (SELECT FROM wallet.replacement WHERE from_currency = p_from) THEN
        RETURN 'other';
    END IF;
    INSERT INTO wallet.dual_period (from_currency, starts_on, ends_on)
        VALUES (p_from, p_starts, p_ends) ON CONFLICT DO NOTHING;
    IF FOUND THEN
        RETURN 'done';
    END IF;
    RETURN CASE WHEN EXISTS (SELECT FROM wallet.dual_period WHERE from_currency = p_from
        AND starts_on = p_starts AND ends_on = p_ends) THEN 'same' ELSE 'other' END;
END;
$$;

REVOKE INSERT, UPDATE, DELETE ON wallet.dual_period FROM wallet_write;
REVOKE EXECUTE ON FUNCTION wallet.fix_period(text, date, date) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION wallet.fix_period(text, date, date) TO wallet_write;
GRANT EXECUTE ON FUNCTION wallet.converted(bigint, bigint, bigint, text) TO wallet_write, wallet_read;
