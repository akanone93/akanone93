-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- The ledger: seal and proof (LED-060 to LED-074). The functions here only store results. The
-- proof itself is made of queries that read, and the hashes are computed outside.

CREATE TABLE ledger.block (
    block_no bigint PRIMARY KEY CHECK (block_no >= 1),
    first_journal uuid NOT NULL,
    last_journal uuid NOT NULL,
    journals integer NOT NULL CHECK (journals >= 1),
    root bytea NOT NULL CHECK (octet_length(root) = 32),
    -- The root of the block before; 32 zero bytes for the first one.
    previous bytea NOT NULL CHECK (octet_length(previous) = 32),
    key_name text NOT NULL CHECK (key_name ~ '^[A-Za-z0-9_.:/+-]{1,100}$'),
    signature bytea NOT NULL CHECK (octet_length(signature) BETWEEN 64 AND 1024),
    sealed_at timestamptz NOT NULL DEFAULT date_trunc('milliseconds', clock_timestamp()),
    cause_id uuid NOT NULL
);
COMMENT ON TABLE ledger.block IS 'Signed blocks, a chain over all journals.';
SELECT kit.keep('ledger.block', 'history');

-- Adds the next block with its journals in their order. BEHIND where another one was faster.
CREATE FUNCTION ledger.add_block(
    p_no bigint, p_previous bytea, p_root bytea, p_key_name text, p_signature bytea,
    p_journals uuid[]
) RETURNS text
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    last_no bigint;
    last_root bytea;
    taken bigint;
BEGIN
    PERFORM pg_advisory_xact_lock(7303, 0);
    SELECT b.block_no, b.root INTO last_no, last_root FROM ledger.block AS b
    ORDER BY b.block_no DESC LIMIT 1;
    IF p_no <> coalesce(last_no, 0) + 1
        OR p_previous <> coalesce(last_root, decode(repeat('00', 32), 'hex'))
        OR EXISTS (SELECT FROM ledger.pending_line AS p WHERE p.journal_id = ANY (p_journals)) THEN
        RETURN 'BEHIND';
    END IF;
    WITH gone AS (
        DELETE FROM ledger.unsealed AS u WHERE u.journal_id = ANY (p_journals)
        RETURNING u.journal_id, u.business_date
    )
    INSERT INTO ledger.block_journal (journal_id, business_date, block_no, place)
    SELECT g.journal_id, g.business_date, p_no, w.place
    FROM unnest(p_journals) WITH ORDINALITY AS w (id, place) JOIN gone AS g ON g.journal_id = w.id;
    GET DIAGNOSTICS taken = ROW_COUNT;
    IF taken <> cardinality(p_journals) THEN
        RAISE EXCEPTION 'a journal of the block does not wait for the seal'
            USING ERRCODE = 'check_violation', CONSTRAINT = 'block_whole';
    END IF;
    INSERT INTO ledger.block (block_no, first_journal, last_journal, journals, root, previous,
        key_name, signature)
    VALUES (p_no, p_journals[1], p_journals[taken], taken, p_root, p_previous, p_key_name,
        p_signature);
    RETURN 'DONE';
END;
$$;

-- The root statements for the watch. A root is written down before it is handed over, so that it
-- is never replaced by another one with the same number.
CREATE TABLE ledger.root (
    n bigint PRIMARY KEY CHECK (n >= 1),
    block_no bigint NOT NULL REFERENCES ledger.block (block_no),
    -- All journals in all blocks up to this one.
    journals bigint NOT NULL,
    head bytea NOT NULL,
    previous bytea NOT NULL,
    made_at timestamptz NOT NULL DEFAULT date_trunc('milliseconds', clock_timestamp()),
    handed_at timestamptz,
    cause_id uuid NOT NULL
);
COMMENT ON TABLE ledger.root IS 'Roots of the chain, as the watch gets them.';
CREATE INDEX root_waiting ON ledger.root (n) WHERE handed_at IS NULL;
SELECT kit.keep('ledger.root', 'state');

CREATE FUNCTION ledger.check_root_change() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF OLD.handed_at IS NOT NULL OR (NEW.n, NEW.block_no, NEW.journals, NEW.head, NEW.previous,
        NEW.made_at) IS DISTINCT FROM (OLD.n, OLD.block_no, OLD.journals, OLD.head, OLD.previous,
        OLD.made_at) THEN
        RAISE EXCEPTION 'a root is never replaced'
            USING ERRCODE = 'check_violation', CONSTRAINT = 'root_fixed';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER root_change BEFORE UPDATE ON ledger.root
    FOR EACH ROW EXECUTE FUNCTION ledger.check_root_change();
ALTER TABLE ledger.root ENABLE ALWAYS TRIGGER root_change;

-- Writes down the root of the present chain. Nothing where no block exists yet.
CREATE FUNCTION ledger.make_root() RETURNS bigint
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    made bigint;
BEGIN
    PERFORM pg_advisory_xact_lock(7305, 0);
    INSERT INTO ledger.root AS r (n, block_no, journals, head, previous)
    SELECT coalesce(l.n, 0) + 1, b.block_no, coalesce(l.journals, 0) + (
            SELECT coalesce(sum(s.journals), 0) FROM ledger.block AS s
            WHERE s.block_no > coalesce(l.block_no, 0) AND s.block_no <= b.block_no),
        b.root, coalesce(l.head, decode(repeat('00', 32), 'hex'))
    FROM (SELECT x.block_no, x.root FROM ledger.block AS x ORDER BY x.block_no DESC LIMIT 1) AS b
    LEFT JOIN (SELECT y.n, y.block_no, y.journals, y.head FROM ledger.root AS y
        ORDER BY y.n DESC LIMIT 1) AS l ON true
    RETURNING r.n INTO made;
    RETURN made;
END;
$$;

CREATE FUNCTION ledger.mark_handed(p_n bigint) RETURNS void
LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    UPDATE ledger.root AS r SET handed_at = date_trunc('milliseconds', clock_timestamp())
    WHERE r.n = p_n AND r.handed_at IS NULL;
$$;

CREATE TABLE ledger.proof (
    number bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    kind text NOT NULL CHECK (kind IN ('partial', 'full')),
    from_date date NOT NULL,
    to_date date NOT NULL,
    result text NOT NULL DEFAULT 'running' CHECK (result IN ('running', 'succeeded', 'failed')),
    -- Everything that older transactions wrote is covered by this proof.
    horizon xid8 NOT NULL DEFAULT pg_snapshot_xmin(pg_current_snapshot()),
    started_at timestamptz NOT NULL DEFAULT date_trunc('milliseconds', clock_timestamp()),
    finished_at timestamptz,
    cause_id uuid NOT NULL,
    CONSTRAINT proof_range CHECK (from_date <= to_date),
    CONSTRAINT proof_finished_has_time CHECK ((result = 'running') = (finished_at IS NULL))
);
COMMENT ON TABLE ledger.proof IS 'Proofs and their results.';
SELECT kit.keep('ledger.proof', 'state');

CREATE FUNCTION ledger.check_proof_change() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF OLD.result <> 'running' OR (NEW.number, NEW.kind, NEW.from_date, NEW.to_date, NEW.horizon,
        NEW.started_at) IS DISTINCT FROM (OLD.number, OLD.kind, OLD.from_date, OLD.to_date,
        OLD.horizon, OLD.started_at) THEN
        RAISE EXCEPTION 'a finished proof never changes'
            USING ERRCODE = 'check_violation', CONSTRAINT = 'proof_fixed';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER proof_change BEFORE UPDATE ON ledger.proof
    FOR EACH ROW EXECUTE FUNCTION ledger.check_proof_change();
ALTER TABLE ledger.proof ENABLE ALWAYS TRIGGER proof_change;

CREATE TABLE ledger.proof_difference (
    proof_number bigint NOT NULL REFERENCES ledger.proof (number),
    place integer NOT NULL,
    check_code text NOT NULL CHECK (check_code ~ '^[a-z][a-z_]{0,59}$'),
    account_id uuid,
    journal_id uuid,
    block_no bigint,
    currency text CHECK (currency ~ '^[A-Z]{3}$'),
    expected bigint,
    found bigint,
    cause_id uuid NOT NULL,
    PRIMARY KEY (proof_number, place)
);
COMMENT ON TABLE ledger.proof_difference IS 'What proofs have found: the evidence.';
CREATE INDEX proof_difference_by_account ON ledger.proof_difference (account_id, proof_number)
    WHERE account_id IS NOT NULL;
SELECT kit.keep('ledger.proof_difference', 'history');

-- Whether a full proof that began after this one has found nothing wrong with the account.
CREATE FUNCTION ledger.is_proven_again(p_account uuid, p_proof bigint) RETURNS boolean
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT coalesce((SELECT NOT EXISTS (SELECT FROM ledger.proof_difference AS d
            WHERE d.proof_number = p.number AND d.account_id = p_account)
        FROM ledger.proof AS p
        WHERE p.kind = 'full' AND p.result <> 'running' AND p.number > p_proof
        ORDER BY p.number DESC LIMIT 1), false);
$$;

-- Starts a proof. Without a first day a partial proof begins with the oldest day that is not
-- closed and a full proof with the first day of all; without a last day both end with the open
-- one. The full proof of a day that is closing is noted there. Nothing for an unknown day.
CREATE FUNCTION ledger.start_proof(p_kind text, p_from date, p_to date) RETURNS bigint
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    first_day date;
    last_day date;
    started bigint;
BEGIN
    SELECT coalesce(p_from, min(d.business_date) FILTER (WHERE p_kind = 'full'
            OR d.state <> 'closed')), coalesce(p_to, max(d.business_date))
    INTO first_day, last_day FROM ledger.day AS d;
    IF first_day > last_day OR (SELECT count(*) FROM ledger.day AS d
        WHERE d.business_date IN (first_day, last_day)) <> 1 + (first_day <> last_day)::integer THEN
        RETURN NULL;
    END IF;
    INSERT INTO ledger.proof AS p (kind, from_date, to_date)
    VALUES (p_kind, first_day, last_day) RETURNING p.number INTO started;
    UPDATE ledger.day AS d SET proof_number = started WHERE p_kind = 'full'
        AND first_day = last_day AND d.business_date = first_day AND d.state = 'closing';
    RETURN started;
END;
$$;

-- Stores the result, keeps the differences, and blocks the accounts concerned. Answers with the
-- accounts that were blocked now and their status before (LED-063).
CREATE FUNCTION ledger.finish_proof(
    p_number bigint, p_checks text[], p_accounts uuid[], p_journals uuid[], p_blocks bigint[],
    p_currencies text[], p_expected bigint[], p_found bigint[]
) RETURNS TABLE (account_id uuid, old_status text)
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    concerned uuid;
BEGIN
    UPDATE ledger.proof AS p SET finished_at = date_trunc('milliseconds', clock_timestamp()),
        result = CASE cardinality(p_checks) WHEN 0 THEN 'succeeded' ELSE 'failed' END
    WHERE p.number = p_number AND p.result = 'running';
    IF NOT FOUND THEN
        RETURN;
    END IF;
    INSERT INTO ledger.proof_difference (proof_number, place, check_code, account_id, journal_id,
        block_no, currency, expected, found)
    SELECT p_number, d.place, d.code, d.account, d.journal, d.block, d.currency, d.expected, d.found
    FROM unnest(p_checks, p_accounts, p_journals, p_blocks, p_currencies, p_expected, p_found)
        WITH ORDINALITY AS d (code, account, journal, block, currency, expected, found, place);
    FOR concerned IN SELECT DISTINCT d.account FROM unnest(p_accounts) AS d (account)
        WHERE d.account IS NOT NULL ORDER BY d.account
    LOOP
        PERFORM ledger.take_account(concerned);
        SELECT a.id, a.status INTO account_id, old_status FROM ledger.account AS a
        WHERE a.id = concerned AND a.status <> 'closed' AND a.failed_proof IS NULL;
        IF FOUND THEN
            PERFORM ledger.write_status(concerned, old_status, 'blocked', 'proof_failed', 'ledger',
                p_number);
            RETURN NEXT;
        END IF;
    END LOOP;
END;
$$;

REVOKE INSERT, UPDATE, DELETE ON ledger.block, ledger.root, ledger.proof, ledger.proof_difference
    FROM ledger_write;
GRANT EXECUTE ON FUNCTION ledger.add_block(bigint, bytea, bytea, text, bytea, uuid[]),
    ledger.make_root(), ledger.mark_handed(bigint), ledger.start_proof(text, date, date),
    ledger.finish_proof(bigint, text[], uuid[], uuid[], bigint[], text[], bigint[], bigint[])
    TO ledger_write;
