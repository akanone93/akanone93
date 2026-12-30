-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- The ledger: the posting function (LED-010 to LED-024, LED-032, LED-040, LED-042, ARC-029). It
-- is the only way to a journal, a line or another booked balance. Everything is checked under
-- the locks before the first row is written.

-- Locks accounts in ascending order of their IDs (ARC-023), so that several calls of one
-- transaction can lock everything they need at once. A busy account is not locked here, because
-- credits to it do not wait.
CREATE FUNCTION ledger.lock_accounts(p_accounts uuid[]) RETURNS SETOF uuid
LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    SELECT b.account_id FROM ledger.balance AS b
    WHERE b.account_id IN (SELECT a.id FROM ledger.account AS a
        WHERE a.id = ANY (p_accounts) AND NOT a.busy)
    ORDER BY b.account_id FOR UPDATE;
$$;

-- Locks the accounts of a journal and answers which of them stay unlocked: busy accounts that
-- the journal cannot bring below their floor. Their lines wait for the roll-up. The shared lock
-- keeps such an account busy and its status as it is.
CREATE FUNCTION ledger.lock_for_journal(p_accounts uuid[], p_sides text[], p_holds uuid[])
RETURNS uuid[]
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    waiting uuid[];
    one uuid;
BEGIN
    SELECT array_agg(a.id ORDER BY a.id) INTO waiting
    FROM ledger.account AS a JOIN ledger.balance AS b ON b.account_id = a.id
    WHERE a.id = ANY (p_accounts) AND a.busy
        AND (b.lowest IS NULL OR NOT EXISTS (
            SELECT FROM unnest(p_accounts, p_sides) AS l (account, side)
            WHERE l.account = a.id AND l.side <> a.normal_side))
        AND NOT EXISTS (SELECT FROM ledger.hold AS h
            WHERE h.id = ANY (p_holds) AND h.account_id = a.id);
    IF waiting IS NOT NULL THEN
        FOREACH one IN ARRAY waiting LOOP
            PERFORM pg_advisory_xact_lock_shared(7301, uuid_hash(one));
        END LOOP;
        SELECT array_agg(a.id) INTO waiting FROM ledger.account AS a
        WHERE a.id = ANY (waiting) AND a.busy;
    END IF;
    waiting := coalesce(waiting, '{}');
    PERFORM FROM ledger.balance AS b
    WHERE b.account_id = ANY (p_accounts) AND b.account_id <> ALL (waiting)
    ORDER BY b.account_id FOR UPDATE;
    RETURN waiting;
END;
$$;

-- The open day, which stays countable for the closing until this transaction ends: whoever
-- closes the day waits for the lock. Nobody who posts ever waits here (LED-017, LED-081).
CREATE FUNCTION ledger.join_day() RETURNS date
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    found_day date;
    confirmed date;
BEGIN
    LOOP
        SELECT d.business_date INTO found_day FROM ledger.day AS d WHERE d.state = 'open';
        IF found_day IS NULL THEN
            RETURN NULL;
        END IF;
        IF pg_try_advisory_xact_lock_shared(7302, found_day - date '2000-01-01') THEN
            SELECT d.business_date INTO confirmed FROM ledger.day AS d WHERE d.state = 'open';
            IF confirmed = found_day THEN
                RETURN found_day;
            END IF;
        END IF;
    END LOOP;
END;
$$;

-- NEW, SAME, or KEY_REUSED where the key belongs to a journal with other content (LED-013).
CREATE FUNCTION ledger.find_repeat(
    p_codes text[], p_movement uuid, p_reverses uuid, p_expected date, p_value date,
    p_accounts uuid[], p_sides text[], p_amounts bigint[], p_currencies text[],
    p_holds uuid[], p_uses bigint[], p_rests boolean[],
    OUT r_outcome text, OUT r_journal uuid
) LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    first ledger.journal;
BEGIN
    SELECT j.* INTO first FROM ledger.journal_key AS k
    JOIN ledger.journal AS j ON j.id = k.journal_id AND j.business_date = k.business_date
    WHERE k.source_key = p_codes[1];
    r_journal := first.id;
    IF first.id IS NULL THEN
        r_outcome := 'NEW';
    ELSIF (first.movement_id, first.rule, first.kind, first.value_date)
            = (p_movement, p_codes[2], p_codes[3], coalesce(p_value, first.business_date))
        AND first.reverses IS NOT DISTINCT FROM p_reverses
        AND coalesce(p_expected, first.business_date) = first.business_date
        AND (SELECT (array_agg(l.account_id ORDER BY l.line_no),
                array_agg(l.side ORDER BY l.line_no), array_agg(l.amount ORDER BY l.line_no),
                array_agg(l.currency ORDER BY l.line_no))
            FROM ledger.line AS l
            WHERE l.journal_id = first.id AND l.business_date = first.business_date)
            = (p_accounts, p_sides, p_amounts, p_currencies)
        AND (SELECT (coalesce(array_agg(c.hold_id ORDER BY c.change_no), '{}'),
                coalesce(array_agg(c.asked ORDER BY c.change_no), '{}'),
                coalesce(array_agg(c.asked_rest ORDER BY c.change_no), '{}'))
            FROM ledger.hold_change AS c WHERE c.journal_id = first.id)
            = (p_holds, p_uses, p_rests) THEN
        r_outcome := 'SAME';
    ELSE
        r_outcome := 'KEY_REUSED';
    END IF;
END;
$$;

-- Whether the current cause is an adjustment with the evidence of staff (LED-063).
CREATE FUNCTION ledger.is_adjustment(p_kind text) RETURNS boolean
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT p_kind = 'adjustment' AND EXISTS (SELECT FROM kit.causes AS c
        WHERE c.id = kit.current_cause() AND c.proof_class = 'staff');
$$;

-- What is wrong with the lines and which account is concerned, or nothing.
CREATE FUNCTION ledger.check_lines(
    p_kind text, p_accounts uuid[], p_sides text[], p_amounts bigint[], p_currencies text[],
    OUT r_outcome text, OUT r_account uuid
) LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    number integer := cardinality(p_accounts);
BEGIN
    IF number NOT BETWEEN 2 AND 1000 OR (cardinality(p_sides), cardinality(p_amounts),
            cardinality(p_currencies)) IS DISTINCT FROM (number, number, number)
        OR EXISTS (SELECT FROM unnest(p_sides, p_amounts) AS l (side, amount)
            WHERE coalesce(l.amount, 0) <= 0 OR l.side NOT IN ('debit', 'credit')) THEN
        r_outcome := 'INVALID_LINES';
        RETURN;
    END IF;
    IF EXISTS (SELECT FROM unnest(p_sides, p_amounts, p_currencies) AS l (side, amount, currency)
        GROUP BY l.currency
        HAVING sum(CASE l.side WHEN 'debit' THEN l.amount ELSE -l.amount END) <> 0) THEN
        r_outcome := 'JOURNAL_UNBALANCED';
        RETURN;
    END IF;
    -- A total stays below half of what the type can hold, so that no roll-up can overflow.
    SELECT f.fault, f.account INTO r_outcome, r_account FROM (
        SELECT l.no, l.account, CASE
            WHEN a.id IS NULL THEN 'ACCOUNT_NOT_FOUND'
            WHEN a.currency <> l.currency THEN 'CURRENCY_MISMATCH'
            WHEN a.status = 'closed' THEN 'ACCOUNT_CLOSED'
            WHEN ledger.is_blocked(a.status, l.side)
                AND NOT (a.failed_proof IS NOT NULL AND ledger.is_adjustment(p_kind))
                THEN 'ACCOUNT_BLOCKED'
            WHEN CASE l.side WHEN 'debit' THEN b.booked_debit ELSE b.booked_credit END
                > 4611686018427387904 - l.amount THEN 'INVALID_LINES' END AS fault
        FROM unnest(p_accounts, p_sides, p_amounts, p_currencies) WITH ORDINALITY
            AS l (account, side, amount, currency, no)
        LEFT JOIN ledger.account AS a ON a.id = l.account
        LEFT JOIN ledger.balance AS b ON b.account_id = l.account
    ) AS f WHERE f.fault IS NOT NULL ORDER BY f.no LIMIT 1;
END;
$$;

-- Whether the lines are those of another journal on the opposite sides (LED-022).
CREATE FUNCTION ledger.check_reversal(
    p_reverses uuid, p_accounts uuid[], p_sides text[], p_amounts bigint[], p_currencies text[]
) RETURNS text
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT CASE
        WHEN original.line_count IS NULL THEN 'JOURNAL_NOT_FOUND'
        WHEN EXISTS (SELECT FROM ledger.journal_key AS k WHERE k.reverses = p_reverses)
            THEN 'ALREADY_REVERSED'
        WHEN original.mirrored IS DISTINCT FROM (
            SELECT array_agg((l.account, l.side, l.amount, l.currency)::text
                ORDER BY l.account, l.side, l.amount, l.currency)
            FROM unnest(p_accounts, p_sides, p_amounts, p_currencies)
                AS l (account, side, amount, currency)) THEN 'INVALID_LINES' END
    FROM (SELECT) AS one LEFT JOIN (
        SELECT count(*) AS line_count, array_agg((m.account_id, m.side, m.amount, m.currency)::text
            ORDER BY m.account_id, m.side, m.amount, m.currency) AS mirrored
        FROM (SELECT l.account_id, CASE l.side WHEN 'debit' THEN 'credit' ELSE 'debit' END AS side,
                l.amount, l.currency
            FROM ledger.journal_key AS k JOIN ledger.line AS l
                ON l.journal_id = k.journal_id AND l.business_date = k.business_date
            WHERE k.journal_id = p_reverses) AS m
        HAVING count(*) > 0
    ) AS original ON true;
$$;

-- What is wrong with the captures of a journal, or how much they free on which accounts. A
-- journal can only use a hold whose account it lowers by at least as much (LED-031, LED-034).
CREATE FUNCTION ledger.check_captures(
    p_accounts uuid[], p_sides text[], p_amounts bigint[],
    p_holds uuid[], p_uses bigint[], p_use_currencies text[], p_rests boolean[],
    OUT r_outcome text, OUT r_accounts uuid[], OUT r_freed bigint[]
) LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF (cardinality(p_uses), cardinality(p_use_currencies), cardinality(p_rests))
            IS DISTINCT FROM (cardinality(p_holds), cardinality(p_holds), cardinality(p_holds))
        OR (SELECT count(DISTINCT h.id) FROM unnest(p_holds) AS h (id)) <> cardinality(p_holds) THEN
        r_outcome := 'INVALID_CAPTURES';
        RETURN;
    END IF;
    SELECT f.fault INTO r_outcome FROM (
        SELECT u.no, CASE
            WHEN h.id IS NULL THEN 'HOLD_NOT_FOUND'
            WHEN h.currency <> u.currency THEN 'CURRENCY_MISMATCH'
            WHEN NOT ledger.is_usable(h.state, h.ending, h.expires_at) THEN 'HOLD_NOT_ACTIVE'
            WHEN u.amount > h.amount - h.captured - h.released THEN 'HOLD_EXCEEDED'
            WHEN coalesce(u.amount, 0) <= 0 OR u.rest IS NULL THEN 'INVALID_CAPTURES' END AS fault
        FROM unnest(p_holds, p_uses, p_use_currencies, p_rests) WITH ORDINALITY
            AS u (hold, amount, currency, rest, no) LEFT JOIN ledger.hold AS h ON h.id = u.hold
    ) AS f WHERE f.fault IS NOT NULL ORDER BY f.no LIMIT 1;
    IF r_outcome IS NOT NULL THEN
        RETURN;
    END IF;
    SELECT array_agg(c.account_id), array_agg(c.freed), CASE WHEN bool_or(c.used > c.lowered)
        THEN 'INVALID_CAPTURES' END INTO r_accounts, r_freed, r_outcome
    FROM (
        SELECT h.account_id, sum(u.amount) AS used,
            sum(CASE WHEN u.rest THEN h.amount - h.captured - h.released ELSE u.amount END)::bigint
                AS freed,
            coalesce((SELECT sum(l.amount) FROM unnest(p_accounts, p_sides, p_amounts)
                AS l (account, side, amount) JOIN ledger.balance AS b ON b.account_id = l.account
                WHERE l.account = h.account_id AND l.side <> b.normal_side), 0) AS lowered
        FROM unnest(p_holds, p_uses, p_rests) AS u (hold, amount, rest)
        JOIN ledger.hold AS h ON h.id = u.hold GROUP BY h.account_id
    ) AS c;
END;
$$;

-- The first account that the journal would bring below its floor, and what is available there.
CREATE FUNCTION ledger.find_shortage(
    p_accounts uuid[], p_sides text[], p_amounts bigint[], p_waiting uuid[],
    p_freed_accounts uuid[], p_freed bigint[], OUT r_account uuid, OUT r_available bigint
) LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT c.account_id, c.usable FROM (
        SELECT b.account_id, min(l.no) AS no, b.lowest, CASE b.normal_side
                WHEN 'debit' THEN b.booked_debit - b.booked_credit
                ELSE b.booked_credit - b.booked_debit END - b.held - b.lowest AS usable,
            sum(CASE l.side WHEN b.normal_side THEN l.amount ELSE -l.amount END)
                + coalesce((SELECT f.freed FROM unnest(p_freed_accounts, p_freed)
                    AS f (account, freed) WHERE f.account = b.account_id), 0) AS change
        FROM unnest(p_accounts, p_sides, p_amounts) WITH ORDINALITY AS l (account, side, amount, no)
        JOIN ledger.balance AS b ON b.account_id = l.account
        WHERE b.lowest IS NOT NULL AND b.account_id <> ALL (p_waiting) GROUP BY b.account_id
    ) AS c WHERE c.change < 0 AND c.usable + c.change < 0 ORDER BY c.no LIMIT 1;
$$;

-- Stores one balanced journal with its captures, or answers why not and stores nothing.
-- p_codes holds the key, the rule and the kind of the journal.
CREATE FUNCTION ledger.post(
    p_id uuid, p_codes text[], p_movement uuid, p_reverses uuid, p_expected date, p_value date,
    p_window integer, p_most_lines integer, p_accounts uuid[], p_sides text[], p_amounts bigint[],
    p_currencies text[], p_holds uuid[], p_uses bigint[], p_use_currencies text[],
    p_rests boolean[],
    OUT r_outcome text, OUT r_account uuid, OUT r_available bigint, OUT r_journal uuid,
    OUT r_business_date date, OUT r_value_date date, OUT r_posted_at timestamptz,
    OUT r_seqs bigint[], OUT r_balances bigint[]
) LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    waiting uuid[] := ledger.lock_for_journal(p_accounts, p_sides, p_holds);
    freed_accounts uuid[];
    freed bigint[];
BEGIN
    SELECT f.r_outcome, f.r_journal INTO r_outcome, r_journal
    FROM ledger.find_repeat(p_codes, p_movement, p_reverses, p_expected, p_value, p_accounts,
        p_sides, p_amounts, p_currencies, p_holds, p_uses, p_rests) AS f;
    IF r_outcome <> 'NEW' THEN
        RETURN;
    END IF;
    -- After the search for the key, so that a repeat finds its journal under lower limits too.
    IF cardinality(p_accounts) > p_most_lines THEN
        r_outcome := 'TOO_MANY_LINES';
        RETURN;
    END IF;
    IF p_codes[2] !~ '^[a-z][a-z0-9_.-]{0,39}:[1-9][0-9]{0,5}$' THEN
        r_outcome := 'INVALID_RULE';
        RETURN;
    END IF;
    -- An adjustment needs the evidence of two staff, on every account (LED-063).
    IF p_codes[3] = 'adjustment' AND NOT ledger.is_adjustment(p_codes[3]) THEN
        r_outcome := 'NOT_ALLOWED';
        RETURN;
    END IF;
    SELECT c.r_outcome, c.r_account INTO r_outcome, r_account FROM ledger.check_lines(
        p_codes[3], p_accounts, p_sides, p_amounts, p_currencies) AS c;
    IF r_outcome IS NULL AND (p_reverses IS NOT NULL OR p_codes[3] = 'reversal') THEN
        r_outcome := CASE WHEN p_reverses IS NULL OR p_codes[3] <> 'reversal' THEN 'INVALID_KIND'
            ELSE ledger.check_reversal(p_reverses, p_accounts, p_sides, p_amounts, p_currencies)
            END;
    END IF;
    IF r_outcome IS NULL AND cardinality(p_holds) > 0 THEN
        SELECT c.r_outcome, c.r_accounts, c.r_freed INTO r_outcome, freed_accounts, freed
        FROM ledger.check_captures(p_accounts, p_sides, p_amounts, p_holds, p_uses,
            p_use_currencies, p_rests) AS c;
    END IF;
    IF r_outcome IS NULL THEN
        SELECT s.r_account, s.r_available, 'INSUFFICIENT_FUNDS'
        INTO r_account, r_available, r_outcome
        FROM ledger.find_shortage(p_accounts, p_sides, p_amounts, waiting, freed_accounts, freed)
            AS s WHERE s.r_account IS NOT NULL;
    END IF;
    IF r_outcome IS NULL THEN
        -- After the locks, so that the days and times of an account follow its positions.
        r_business_date := ledger.join_day();
        r_posted_at := date_trunc('milliseconds', clock_timestamp());
        r_value_date := coalesce(p_value, r_business_date);
        r_outcome := CASE
            WHEN r_business_date IS NULL OR p_expected <> r_business_date THEN 'DAY_CLOSED'
            WHEN r_value_date > r_business_date OR r_value_date < r_business_date - p_window
                THEN 'INVALID_VALUE_DATE' END;
    END IF;
    IF r_outcome IS NOT NULL THEN
        RETURN;
    END IF;
    INSERT INTO ledger.journal_key (source_key, journal_id, reverses, business_date)
    VALUES (p_codes[1], p_id, p_reverses, r_business_date) ON CONFLICT DO NOTHING;
    IF NOT FOUND THEN
        -- Somebody else was faster with this key, or with the reversal of the same journal.
        SELECT CASE f.r_outcome WHEN 'NEW' THEN 'ALREADY_REVERSED' ELSE f.r_outcome END, f.r_journal
        INTO r_outcome, r_journal FROM ledger.find_repeat(p_codes, p_movement, p_reverses,
            p_expected, p_value, p_accounts, p_sides, p_amounts, p_currencies, p_holds, p_uses,
            p_rests) AS f;
        RETURN;
    END IF;
    r_outcome := 'DONE';
    r_journal := p_id;
    INSERT INTO ledger.journal (id, source_key, movement_id, rule, kind, reverses, business_date,
        value_date, posted_at, line_count)
    VALUES (p_id, p_codes[1], p_movement, p_codes[2], p_codes[3], p_reverses, r_business_date,
        r_value_date, r_posted_at, cardinality(p_accounts));
    SELECT w.r_seqs, w.r_balances INTO r_seqs, r_balances FROM ledger.write_lines(p_id,
        r_business_date, r_posted_at, p_accounts, p_sides, p_amounts, p_currencies, waiting,
        freed_accounts, freed) AS w;
    FOR place IN 1..cardinality(p_holds) LOOP
        PERFORM ledger.change_hold(p_holds[place], 'captured', p_uses[place],
            CASE WHEN p_rests[place] THEN (SELECT h.amount - h.captured - h.released
                FROM ledger.hold AS h WHERE h.id = p_holds[place]) - p_uses[place] ELSE 0 END,
            NULL, NULL, p_id, p_uses[place], p_rests[place]);
    END LOOP;
    INSERT INTO ledger.unsealed (journal_id, business_date, posted_at)
    VALUES (p_id, r_business_date, r_posted_at);
END;
$$;

-- Writes the lines with their positions and changes the balances of the locked accounts.
CREATE FUNCTION ledger.write_lines(
    p_id uuid, p_day date, p_at timestamptz, p_accounts uuid[], p_sides text[],
    p_amounts bigint[], p_currencies text[], p_waiting uuid[], p_freed_accounts uuid[],
    p_freed bigint[], OUT r_seqs bigint[], OUT r_balances bigint[]
) LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    WITH written AS (
        INSERT INTO ledger.line AS w (journal_id, line_no, account_id, side, amount, currency,
            account_seq, balance_after, business_date, posted_at)
        SELECT p_id, l.no, l.account, l.side, l.amount, l.currency,
            CASE WHEN b.account_id <> ALL (p_waiting) THEN
                b.last_seq + row_number() OVER own END,
            CASE WHEN b.account_id <> ALL (p_waiting) THEN (CASE b.normal_side
                WHEN 'debit' THEN b.booked_debit - b.booked_credit
                ELSE b.booked_credit - b.booked_debit END + sum(CASE l.side
                WHEN b.normal_side THEN l.amount ELSE -l.amount END) OVER own)::bigint END,
            p_day, p_at
        FROM unnest(p_accounts, p_sides, p_amounts, p_currencies) WITH ORDINALITY
            AS l (account, side, amount, currency, no)
        JOIN ledger.balance AS b ON b.account_id = l.account
        WINDOW own AS (PARTITION BY l.account ORDER BY l.no)
        RETURNING w.line_no, w.account_seq, w.balance_after
    )
    SELECT array_agg(w.account_seq ORDER BY w.line_no),
        array_agg(w.balance_after ORDER BY w.line_no)
    INTO r_seqs, r_balances FROM written AS w;
    UPDATE ledger.balance AS b SET booked_debit = b.booked_debit + c.debit,
        booked_credit = b.booked_credit + c.credit, held = b.held - c.freed,
        last_seq = b.last_seq + c.lines, version = b.version + 1
    FROM (
        SELECT l.account, count(*) AS lines,
            coalesce(sum(l.amount) FILTER (WHERE l.side = 'debit'), 0)::bigint AS debit,
            coalesce(sum(l.amount) FILTER (WHERE l.side = 'credit'), 0)::bigint AS credit,
            coalesce((SELECT f.freed FROM unnest(p_freed_accounts, p_freed) AS f (account, freed)
                WHERE f.account = l.account), 0) AS freed
        FROM unnest(p_accounts, p_sides, p_amounts) AS l (account, side, amount)
        WHERE l.account <> ALL (p_waiting) GROUP BY l.account
    ) AS c WHERE b.account_id = c.account;
    IF cardinality(p_waiting) > 0 THEN
        INSERT INTO ledger.pending_line (account_id, journal_id, line_no, side, amount,
            business_date, posted_at)
        SELECT l.account, p_id, l.no, l.side, l.amount, p_day, p_at
        FROM unnest(p_accounts, p_sides, p_amounts) WITH ORDINALITY AS l (account, side, amount, no)
        WHERE l.account = ANY (p_waiting);
    END IF;
END;
$$;

-- Makes the transaction impossible to complete. Called when one of several changes that belong
-- together is refused after others were written (LED-023).
CREATE FUNCTION ledger.refuse_all() RETURNS text
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    RAISE EXCEPTION 'one of several changes was refused'
        USING ERRCODE = 'check_violation', CONSTRAINT = 'all_or_none';
END;
$$;

GRANT EXECUTE ON FUNCTION ledger.lock_accounts(uuid[]), ledger.refuse_all(),
    ledger.post(uuid, text[], uuid, uuid, date, date, integer, integer, uuid[], text[], bigint[],
        text[], uuid[], bigint[], text[], boolean[])
    TO ledger_write;
