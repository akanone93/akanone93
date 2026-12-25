-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- Statements of the safeguarded bank accounts (WAL-054). A version is taken once and never
-- changed; a correction is a further version of its day.

CREATE TABLE wallet.statement (
    account_id uuid NOT NULL,
    business_date date NOT NULL,
    version integer NOT NULL CHECK (version > 0),
    currency text NOT NULL CHECK (currency ~ '^[A-Z]{3}$'),
    opening bigint NOT NULL,
    closing bigint NOT NULL,
    content text NOT NULL,
    cause_id uuid NOT NULL,
    PRIMARY KEY (account_id, business_date, version)
);
SELECT kit.keep('wallet.statement', 'history');

-- Outcomes: done, repeat, refused (an account that is no safeguarded account of the ledger in
-- this currency, another content under the version, a version that is not the next, or an opening
-- balance that is not the closing balance of the day before it).
CREATE FUNCTION wallet.put_statement(p_account uuid, p_date text, p_version integer,
    p_currency text, p_opening bigint, p_closing bigint, p_content text)
RETURNS text LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    day date := p_date::date;
    kept text;
    latest integer;
    before record;
BEGIN
    IF NOT EXISTS (SELECT FROM ledger.account AS a
        WHERE a.id = p_account AND a.code = '1000' AND a.currency = p_currency)
    THEN
        RETURN 'refused';
    END IF;
    PERFORM pg_advisory_xact_lock(7363, hashtext(p_account::text));
    SELECT s.content INTO kept FROM wallet.statement AS s
        WHERE s.account_id = p_account AND s.business_date = day AND s.version = p_version;
    IF FOUND THEN
        RETURN CASE WHEN kept = p_content THEN 'repeat' ELSE 'refused' END;
    END IF;
    SELECT max(s.version) INTO latest FROM wallet.statement AS s
        WHERE s.account_id = p_account AND s.business_date = day;
    IF p_version <> coalesce(latest, 0) + 1 THEN
        RETURN 'refused';
    END IF;
    SELECT s.closing, s.currency INTO before FROM wallet.statement AS s
        WHERE s.account_id = p_account AND s.business_date < day
        ORDER BY s.business_date DESC, s.version DESC LIMIT 1;
    IF FOUND AND (before.closing <> p_opening OR before.currency <> p_currency) THEN
        RETURN 'refused';
    END IF;
    INSERT INTO wallet.statement (account_id, business_date, version, currency, opening,
            closing, content)
        VALUES (p_account, day, p_version, p_currency, p_opening, p_closing, p_content);
    RETURN 'done';
END;
$$;

REVOKE INSERT, UPDATE, DELETE ON wallet.statement FROM wallet_write;
REVOKE EXECUTE ON FUNCTION
    wallet.put_statement(uuid, text, integer, text, bigint, bigint, text) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION
    wallet.put_statement(uuid, text, integer, text, bigint, bigint, text) TO wallet_write;
