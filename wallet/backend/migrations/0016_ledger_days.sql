-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- The ledger: change and closing of the business day (LED-080 to LED-087).

CREATE TABLE ledger.day_balance (
    account_id uuid NOT NULL,
    business_date date NOT NULL,
    booked_debit bigint NOT NULL CHECK (booked_debit >= 0),
    booked_credit bigint NOT NULL CHECK (booked_credit >= 0),
    cause_id uuid NOT NULL,
    PRIMARY KEY (account_id, business_date)
) PARTITION BY RANGE (business_date);
COMMENT ON TABLE ledger.day_balance IS 'Closing balances of the accounts that changed on a day.';
SELECT kit.keep('ledger.day_balance', 'history');
CREATE TRIGGER fixed_row BEFORE UPDATE OR DELETE ON ledger.day_balance
    FOR EACH ROW EXECUTE FUNCTION kit.refuse_statement();
ALTER TABLE ledger.day_balance ENABLE ALWAYS TRIGGER fixed_row;

CREATE TABLE ledger.day_total (
    business_date date NOT NULL REFERENCES ledger.day (business_date),
    code text NOT NULL CHECK (code ~ '^[A-Za-z0-9_.:/+-]{1,100}$'),
    currency text NOT NULL CHECK (currency ~ '^[A-Z]{3}$'),
    debit bigint NOT NULL CHECK (debit >= 0),
    credit bigint NOT NULL CHECK (credit >= 0),
    cause_id uuid NOT NULL,
    PRIMARY KEY (business_date, code, currency)
);
COMMENT ON TABLE ledger.day_total IS 'Totals of a day per account code and currency.';
SELECT kit.keep('ledger.day_total', 'history');

-- Moves on by one day if the day that is due is later than the open one, and answers with the
-- day that was opened. Days are never left out (LED-086). The very first call opens the day
-- that is due. Nobody who posts waits for this.
CREATE FUNCTION ledger.turn_day(p_due date) RETURNS date
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    open_day date;
    next_day date;
BEGIN
    PERFORM pg_advisory_xact_lock(7304, 0);
    SELECT d.business_date INTO open_day FROM ledger.day AS d WHERE d.state = 'open';
    IF p_due <= open_day THEN
        RETURN NULL;
    END IF;
    next_day := coalesce(open_day + 1, p_due);
    PERFORM ledger.add_month(next_day),
        ledger.add_month((date_trunc('month', next_day) + interval '1 month')::date);
    UPDATE ledger.day AS d SET state = 'closing' WHERE d.business_date = open_day;
    INSERT INTO ledger.day (business_date, state) VALUES (next_day, 'open');
    RETURN next_day;
END;
$$;

-- Waits for the journals of a closing day that are on their way, then writes its closing
-- balances, totals and number of journals, once and for ever.
CREATE FUNCTION ledger.settle_day(p_day date) RETURNS text
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    found_day ledger.day;
BEGIN
    PERFORM pg_advisory_xact_lock(7304, 1);
    SELECT d.* INTO found_day FROM ledger.day AS d WHERE d.business_date = p_day;
    IF found_day.state IS DISTINCT FROM 'closing' OR found_day.settled_at IS NOT NULL THEN
        RETURN CASE WHEN found_day.settled_at IS NOT NULL THEN 'SAME' ELSE 'NOT_CLOSING' END;
    END IF;
    IF EXISTS (SELECT FROM ledger.day AS d
        WHERE d.business_date < p_day AND d.settled_at IS NULL) THEN
        RETURN 'NOT_CLOSING';
    END IF;
    PERFORM pg_advisory_xact_lock(7302, p_day - date '2000-01-01');
    INSERT INTO ledger.day_balance (account_id, business_date, booked_debit, booked_credit)
    SELECT m.account_id, p_day, coalesce(e.booked_debit, 0) + m.debit,
        coalesce(e.booked_credit, 0) + m.credit
    FROM (
        SELECT l.account_id,
            coalesce(sum(l.amount) FILTER (WHERE l.side = 'debit'), 0)::bigint AS debit,
            coalesce(sum(l.amount) FILTER (WHERE l.side = 'credit'), 0)::bigint AS credit
        FROM ledger.line AS l WHERE l.business_date = p_day GROUP BY l.account_id
    ) AS m LEFT JOIN LATERAL (
        SELECT b.booked_debit, b.booked_credit FROM ledger.day_balance AS b
        WHERE b.account_id = m.account_id AND b.business_date < p_day
        ORDER BY b.business_date DESC LIMIT 1
    ) AS e ON true;
    INSERT INTO ledger.day_total (business_date, code, currency, debit, credit)
    SELECT p_day, a.code, l.currency,
        coalesce(sum(l.amount) FILTER (WHERE l.side = 'debit'), 0)::bigint,
        coalesce(sum(l.amount) FILTER (WHERE l.side = 'credit'), 0)::bigint
    FROM ledger.line AS l JOIN ledger.account AS a ON a.id = l.account_id
    WHERE l.business_date = p_day GROUP BY a.code, l.currency;
    UPDATE ledger.day AS d SET settled_at = date_trunc('milliseconds', clock_timestamp()),
        journals = (SELECT count(*) FROM ledger.journal AS j WHERE j.business_date = p_day)
    WHERE d.business_date = p_day;
    RETURN 'DONE';
END;
$$;

-- Closes a settled day whose last full proof has succeeded. Final (LED-082, LED-084).
CREATE FUNCTION ledger.close_day(p_day date) RETURNS text
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    PERFORM pg_advisory_xact_lock(7304, 1);
    UPDATE ledger.day AS d SET state = 'closed',
        closed_at = date_trunc('milliseconds', clock_timestamp())
    WHERE d.business_date = p_day AND d.state = 'closing' AND d.settled_at IS NOT NULL
        AND EXISTS (SELECT FROM ledger.proof AS p WHERE p.number = d.proof_number
            AND p.kind = 'full' AND p.result = 'succeeded' AND p.started_at >= d.settled_at
            AND p_day BETWEEN p.from_date AND p.to_date);
    IF FOUND THEN
        RETURN 'DONE';
    END IF;
    RETURN CASE WHEN EXISTS (SELECT FROM ledger.day AS d
        WHERE d.business_date = p_day AND d.state = 'closed') THEN 'SAME' ELSE 'NOT_PROVEN' END;
END;
$$;

REVOKE INSERT, UPDATE, DELETE ON ledger.day_balance, ledger.day_total FROM ledger_write;
GRANT EXECUTE ON FUNCTION ledger.turn_day(date), ledger.settle_day(date), ledger.close_day(date)
    TO ledger_write;
