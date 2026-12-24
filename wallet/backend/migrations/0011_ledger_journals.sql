-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- The ledger: business days, journals and lines (LED-010 to LED-022, LED-090, LED-091).

CREATE TABLE ledger.day (
    business_date date PRIMARY KEY,
    state text NOT NULL CHECK (state IN ('open', 'closing', 'closed')),
    opened_at timestamptz NOT NULL DEFAULT date_trunc('milliseconds', clock_timestamp()),
    -- When every journal of the day was stored and the closing balances were written.
    settled_at timestamptz,
    closed_at timestamptz,
    journals bigint CHECK (journals >= 0),
    -- The number of the last full proof of the day.
    proof_number bigint,
    cause_id uuid NOT NULL,
    CONSTRAINT day_settled_has_number CHECK ((settled_at IS NULL) = (journals IS NULL)),
    CONSTRAINT day_open_is_not_settled CHECK (state <> 'open' OR settled_at IS NULL),
    CONSTRAINT day_closed_is_proven CHECK (state <> 'closed'
        OR (settled_at IS NOT NULL AND closed_at IS NOT NULL AND proof_number IS NOT NULL))
);
COMMENT ON TABLE ledger.day IS 'Business days. Exactly one is open.';
CREATE UNIQUE INDEX day_one_open ON ledger.day ((state = 'open')) WHERE state = 'open';
SELECT kit.keep('ledger.day', 'state');

CREATE FUNCTION ledger.check_day_change() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF OLD.state = 'closed' OR NEW.business_date <> OLD.business_date
        OR NEW.opened_at <> OLD.opened_at
        OR (OLD.settled_at IS NOT NULL
            AND (NEW.settled_at, NEW.journals) IS DISTINCT FROM (OLD.settled_at, OLD.journals))
        OR (OLD.state, NEW.state) NOT IN (('open', 'closing'), ('closing', 'closing'),
            ('closing', 'closed')) THEN
        RAISE EXCEPTION 'this change of a business day is not allowed'
            USING ERRCODE = 'check_violation', CONSTRAINT = 'day_order';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER day_change BEFORE UPDATE ON ledger.day
    FOR EACH ROW EXECUTE FUNCTION ledger.check_day_change();
ALTER TABLE ledger.day ENABLE ALWAYS TRIGGER day_change;

-- At the end of a transaction that touched a day, one is open.
CREATE FUNCTION ledger.check_one_open() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF NOT EXISTS (SELECT FROM ledger.day AS d WHERE d.state = 'open') THEN
        RAISE EXCEPTION 'one business day has to be open'
            USING ERRCODE = 'check_violation', CONSTRAINT = 'day_one_open';
    END IF;
    RETURN NULL;
END;
$$;
CREATE CONSTRAINT TRIGGER day_open AFTER INSERT OR UPDATE ON ledger.day
    DEFERRABLE INITIALLY DEFERRED FOR EACH ROW EXECUTE FUNCTION ledger.check_one_open();
ALTER TABLE ledger.day ENABLE ALWAYS TRIGGER day_open;

-- One key is one journal, for ever and over all months. A partitioned table cannot promise that.
CREATE TABLE ledger.journal_key (
    source_key text PRIMARY KEY CHECK (source_key ~ '^[A-Za-z0-9_.:/+-]{1,100}$'),
    journal_id uuid NOT NULL CONSTRAINT journal_key_one_journal UNIQUE,
    reverses uuid CONSTRAINT journal_key_reversed_once UNIQUE,
    business_date date NOT NULL,
    cause_id uuid NOT NULL,
    CONSTRAINT journal_key_not_itself CHECK (reverses <> journal_id)
);
COMMENT ON TABLE ledger.journal_key IS 'The key of every journal, where it is found, and what it reverses.';
SELECT kit.keep('ledger.journal_key', 'history');

CREATE TABLE ledger.journal (
    id uuid NOT NULL,
    source_key text NOT NULL CHECK (length(source_key) <= 100),
    movement_id uuid NOT NULL,
    -- Type of the movement and version of its posting rule, from 1 (LED-020).
    rule text NOT NULL CHECK (rule ~ '^[a-z][a-z0-9_.-]{0,39}:[1-9][0-9]{0,5}$'),
    kind text NOT NULL CHECK (kind ~ '^[a-z][a-z0-9_]{0,99}$'),
    reverses uuid,
    business_date date NOT NULL,
    value_date date NOT NULL,
    posted_at timestamptz NOT NULL,
    line_count integer NOT NULL CONSTRAINT journal_line_count CHECK (line_count BETWEEN 2 AND 1000),
    cause_id uuid NOT NULL,
    PRIMARY KEY (id, business_date),
    CONSTRAINT journal_value_not_later CHECK (value_date <= business_date),
    CONSTRAINT journal_reversal_names_original CHECK ((kind = 'reversal') = (reverses IS NOT NULL))
) PARTITION BY RANGE (business_date);
COMMENT ON TABLE ledger.journal IS 'Journals. The number of the block stands in block_journal, because a journal never changes.';
CREATE INDEX journal_by_movement ON ledger.journal (movement_id);
CREATE INDEX journal_by_time ON ledger.journal (posted_at, id);
CREATE INDEX journal_by_date ON ledger.journal USING brin (business_date);
SELECT kit.keep('ledger.journal', 'history');

CREATE TABLE ledger.line (
    journal_id uuid NOT NULL,
    line_no integer NOT NULL CHECK (line_no >= 1),
    account_id uuid NOT NULL,
    side text NOT NULL CHECK (side IN ('debit', 'credit')),
    amount bigint NOT NULL CONSTRAINT line_amount_above_zero CHECK (amount > 0),
    currency text NOT NULL CHECK (length(currency) = 3),
    -- Empty for a line that waited for the roll-up; then rolled_line has both values.
    account_seq bigint CHECK (account_seq >= 1),
    balance_after bigint,
    business_date date NOT NULL,
    posted_at timestamptz NOT NULL,
    cause_id uuid NOT NULL,
    PRIMARY KEY (journal_id, line_no, business_date),
    CONSTRAINT line_place_whole CHECK ((account_seq IS NULL) = (balance_after IS NULL)),
    CONSTRAINT line_place_once UNIQUE (account_id, account_seq, business_date)
) PARTITION BY RANGE (business_date);
COMMENT ON TABLE ledger.line IS 'The lines of the journals: the money itself.';
CREATE INDEX line_by_account ON ledger.line (account_id, posted_at, journal_id, line_no);
CREATE INDEX line_by_date ON ledger.line USING brin (business_date);
SELECT kit.keep('ledger.line', 'history');

-- The place that the roll-up has given to a line of a busy account.
CREATE TABLE ledger.rolled_line (
    journal_id uuid NOT NULL,
    line_no integer NOT NULL,
    account_id uuid NOT NULL,
    account_seq bigint NOT NULL CHECK (account_seq >= 1),
    balance_after bigint NOT NULL,
    business_date date NOT NULL,
    cause_id uuid NOT NULL,
    PRIMARY KEY (journal_id, line_no, business_date),
    CONSTRAINT rolled_line_place_once UNIQUE (account_id, account_seq, business_date)
) PARTITION BY RANGE (business_date);
COMMENT ON TABLE ledger.rolled_line IS 'Position and balance of lines that waited for the roll-up.';
SELECT kit.keep('ledger.rolled_line', 'history');

-- Lines of busy accounts that are not in the balance yet. They count as booked, not as available.
CREATE TABLE ledger.pending_line (
    account_id uuid NOT NULL,
    journal_id uuid NOT NULL,
    line_no integer NOT NULL,
    side text NOT NULL CHECK (side IN ('debit', 'credit')),
    amount bigint NOT NULL CHECK (amount > 0),
    business_date date NOT NULL,
    posted_at timestamptz NOT NULL,
    cause_id uuid NOT NULL,
    PRIMARY KEY (account_id, journal_id, line_no)
);
COMMENT ON TABLE ledger.pending_line IS 'Lines of busy accounts that wait for the roll-up.';
SELECT kit.keep('ledger.pending_line', 'passing');

-- Journals that no block holds yet.
CREATE TABLE ledger.unsealed (
    journal_id uuid PRIMARY KEY,
    business_date date NOT NULL,
    posted_at timestamptz NOT NULL,
    cause_id uuid NOT NULL
);
COMMENT ON TABLE ledger.unsealed IS 'Journals that wait for the seal.';
SELECT kit.keep('ledger.unsealed', 'passing');

-- Which block holds a journal, and its place there.
CREATE TABLE ledger.block_journal (
    journal_id uuid NOT NULL,
    business_date date NOT NULL,
    block_no bigint NOT NULL,
    place integer NOT NULL CHECK (place >= 1),
    cause_id uuid NOT NULL,
    PRIMARY KEY (journal_id, business_date)
) PARTITION BY RANGE (business_date);
COMMENT ON TABLE ledger.block_journal IS 'The block of each journal: the field block_no of the journal.';
CREATE INDEX block_journal_by_block ON ledger.block_journal (block_no, place);
SELECT kit.keep('ledger.block_journal', 'history');

-- The rows of these tables are refused also where somebody names a month directly.
CREATE TRIGGER fixed_row BEFORE UPDATE OR DELETE ON ledger.journal
    FOR EACH ROW EXECUTE FUNCTION kit.refuse_statement();
CREATE TRIGGER fixed_row BEFORE UPDATE OR DELETE ON ledger.line
    FOR EACH ROW EXECUTE FUNCTION kit.refuse_statement();
CREATE TRIGGER fixed_row BEFORE UPDATE OR DELETE ON ledger.rolled_line
    FOR EACH ROW EXECUTE FUNCTION kit.refuse_statement();
CREATE TRIGGER fixed_row BEFORE UPDATE OR DELETE ON ledger.block_journal
    FOR EACH ROW EXECUTE FUNCTION kit.refuse_statement();
ALTER TABLE ledger.journal ENABLE ALWAYS TRIGGER fixed_row;
ALTER TABLE ledger.line ENABLE ALWAYS TRIGGER fixed_row;
ALTER TABLE ledger.rolled_line ENABLE ALWAYS TRIGGER fixed_row;
ALTER TABLE ledger.block_journal ENABLE ALWAYS TRIGGER fixed_row;

-- Makes the parts of the tables that grow for the month of a date. A part is made first and
-- joined then, so that nobody who posts has to wait.
CREATE FUNCTION ledger.add_month(p_date date) RETURNS void
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    first_day date := date_trunc('month', p_date)::date;
    next_month date := (date_trunc('month', p_date) + interval '1 month')::date;
    grown text;
    part text;
BEGIN
    FOREACH grown IN ARRAY ARRAY['journal', 'line', 'rolled_line', 'block_journal',
        'day_balance'] LOOP
        part := grown || '_' || to_char(first_day, 'YYYY_MM');
        CONTINUE WHEN to_regclass('ledger.' || part) IS NOT NULL;
        EXECUTE format('CREATE TABLE ledger.%I (LIKE ledger.%I INCLUDING ALL)', part, grown);
        EXECUTE format('ALTER TABLE ledger.%I ATTACH PARTITION ledger.%I
            FOR VALUES FROM (%L) TO (%L)', grown, part, first_day, next_month);
        EXECUTE format('CREATE TRIGGER fixed_part BEFORE TRUNCATE ON ledger.%I
            FOR EACH STATEMENT EXECUTE FUNCTION kit.refuse_statement()', part);
        EXECUTE format('ALTER TABLE ledger.%I ENABLE ALWAYS TRIGGER fixed_part', part);
    END LOOP;
END;
$$;

-- Lines come with their journal, all at once, on a day that is not settled, and balance in each
-- currency. So nothing can be added to a journal later.
CREATE FUNCTION ledger.check_added_lines() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF EXISTS (SELECT FROM added_lines AS l GROUP BY l.journal_id, l.currency
        HAVING sum(CASE l.side WHEN 'debit' THEN l.amount ELSE -l.amount END) <> 0) THEN
        RAISE EXCEPTION 'debits and credits differ'
            USING ERRCODE = 'check_violation', CONSTRAINT = 'journal_balanced';
    END IF;
    IF EXISTS (SELECT FROM added_lines AS l LEFT JOIN ledger.account AS a ON a.id = l.account_id
        WHERE a.currency IS DISTINCT FROM l.currency) THEN
        RAISE EXCEPTION 'a line does not fit its account'
            USING ERRCODE = 'check_violation', CONSTRAINT = 'line_fits_account';
    END IF;
    IF EXISTS (SELECT FROM added_lines AS l
        LEFT JOIN ledger.journal AS j ON j.id = l.journal_id AND j.business_date = l.business_date
        LEFT JOIN ledger.day AS d ON d.business_date = l.business_date
        GROUP BY l.journal_id, j.id, j.line_count, j.posted_at, j.cause_id, d.business_date
        HAVING j.id IS NULL OR count(*) <> j.line_count OR max(l.line_no) <> j.line_count
            OR bool_or(l.posted_at <> j.posted_at OR l.cause_id <> j.cause_id)
            OR d.business_date IS NULL OR d.settled_at IS NOT NULL) THEN
        RAISE EXCEPTION 'lines without their journal'
            USING ERRCODE = 'check_violation', CONSTRAINT = 'journal_whole';
    END IF;
    RETURN NULL;
END;
$$;
CREATE TRIGGER whole_journal AFTER INSERT ON ledger.line REFERENCING NEW TABLE AS added_lines
    FOR EACH STATEMENT EXECUTE FUNCTION ledger.check_added_lines();
ALTER TABLE ledger.line ENABLE ALWAYS TRIGGER whole_journal;

-- At the end of the transaction a journal has its key and its lines.
CREATE FUNCTION ledger.check_added_journal() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF NOT EXISTS (SELECT FROM ledger.line AS l WHERE l.journal_id = NEW.id AND l.line_no = 1
            AND l.business_date = NEW.business_date)
        OR NOT EXISTS (SELECT FROM ledger.journal_key AS k WHERE k.source_key = NEW.source_key
            AND k.journal_id = NEW.id AND k.business_date = NEW.business_date
            AND k.reverses IS NOT DISTINCT FROM NEW.reverses) THEN
        RAISE EXCEPTION 'a journal without key or lines'
            USING ERRCODE = 'check_violation', CONSTRAINT = 'journal_whole';
    END IF;
    RETURN NULL;
END;
$$;
CREATE CONSTRAINT TRIGGER whole_journal AFTER INSERT ON ledger.journal
    DEFERRABLE INITIALLY DEFERRED FOR EACH ROW EXECUTE FUNCTION ledger.check_added_journal();
ALTER TABLE ledger.journal ENABLE ALWAYS TRIGGER whole_journal;

REVOKE INSERT, UPDATE, DELETE ON ledger.day, ledger.journal_key, ledger.journal, ledger.line,
    ledger.rolled_line, ledger.pending_line, ledger.unsealed, ledger.block_journal
    FROM ledger_write;
