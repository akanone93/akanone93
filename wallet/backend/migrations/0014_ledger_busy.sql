-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- The ledger: the roll-up of busy accounts (LED-040 to LED-043).

-- Gives waiting lines of one account their positions and adds them to the balance. The balance
-- of the account has to be locked. Credits that arrive meanwhile wait for the next time.
CREATE FUNCTION ledger.roll_up_account(p_account uuid) RETURNS bigint
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    rolled bigint;
BEGIN
    WITH taken AS (
        DELETE FROM ledger.pending_line AS p WHERE p.account_id = p_account
        RETURNING p.journal_id, p.line_no, p.side, p.amount, p.business_date, p.posted_at
    ), placed AS (
        INSERT INTO ledger.rolled_line (journal_id, line_no, account_id, account_seq,
            balance_after, business_date)
        SELECT t.journal_id, t.line_no, p_account, b.last_seq + row_number() OVER own,
            (CASE b.normal_side WHEN 'debit' THEN b.booked_debit - b.booked_credit
                ELSE b.booked_credit - b.booked_debit END + sum(CASE t.side
                WHEN b.normal_side THEN t.amount ELSE -t.amount END) OVER own)::bigint,
            t.business_date
        FROM taken AS t JOIN ledger.balance AS b ON b.account_id = p_account
        WINDOW own AS (ORDER BY t.posted_at, t.journal_id, t.line_no)
    )
    UPDATE ledger.balance AS b SET booked_debit = b.booked_debit + s.debit,
        booked_credit = b.booked_credit + s.credit, last_seq = b.last_seq + s.lines,
        version = b.version + 1
    FROM (
        SELECT count(*) AS lines,
            coalesce(sum(t.amount) FILTER (WHERE t.side = 'debit'), 0)::bigint AS debit,
            coalesce(sum(t.amount) FILTER (WHERE t.side = 'credit'), 0)::bigint AS credit
        FROM taken AS t
    ) AS s WHERE b.account_id = p_account AND s.lines > 0 RETURNING s.lines INTO rolled;
    RETURN coalesce(rolled, 0);
END;
$$;

-- Rolls up these accounts, or all that have waiting lines, and answers how many lines there were.
CREATE FUNCTION ledger.roll_up(p_accounts uuid[]) RETURNS bigint
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    waiting uuid[] := ARRAY(SELECT DISTINCT p.account_id FROM ledger.pending_line AS p
        WHERE p_accounts IS NULL OR p.account_id = ANY (p_accounts));
    one uuid;
    rolled bigint := 0;
BEGIN
    FOR one IN SELECT b.account_id FROM ledger.balance AS b
        WHERE b.account_id = ANY (waiting) ORDER BY b.account_id FOR UPDATE
    LOOP
        rolled := rolled + ledger.roll_up_account(one);
    END LOOP;
    RETURN rolled;
END;
$$;

-- Marks or unmarks an account. Waits for credits that are on their way and rolls them up, so
-- the balance is the same before and after.
CREATE FUNCTION ledger.set_busy(p_account uuid, p_busy boolean) RETURNS text
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    found_status text;
BEGIN
    PERFORM ledger.take_account(p_account);
    SELECT a.status INTO found_status FROM ledger.account AS a WHERE a.id = p_account;
    IF found_status IS NULL OR found_status = 'closed' THEN
        RETURN CASE WHEN found_status IS NULL THEN 'ACCOUNT_NOT_FOUND' ELSE 'ACCOUNT_CLOSED' END;
    END IF;
    PERFORM ledger.roll_up_account(p_account);
    UPDATE ledger.account AS a SET busy = p_busy WHERE a.id = p_account AND a.busy <> p_busy;
    RETURN 'DONE';
END;
$$;

GRANT EXECUTE ON FUNCTION ledger.roll_up(uuid[]), ledger.set_busy(uuid, boolean) TO ledger_write;
