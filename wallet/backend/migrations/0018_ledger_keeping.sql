-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- The ledger: what the seal, the proof and the closing of days need to read and to take.
-- Class of advisory locks: 7307 one proof that is being finished.

-- Everything of a journal that the seal covers, as one JSON text. Dates are numbers of days and
-- times are microseconds, so that no setting of a session changes the answer. Positions of lines
-- that waited for the roll-up are those the roll-up gave.
CREATE FUNCTION ledger.journal_text(p_id uuid, p_date date) RETURNS text
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT json_build_array(j.id, j.business_date - date '2000-01-01', j.source_key,
        j.movement_id, j.rule, j.kind, j.reverses, j.value_date - date '2000-01-01',
        (extract(epoch FROM j.posted_at) * 1000000)::bigint, j.line_count, j.cause_id,
        (SELECT json_agg(json_build_array(l.line_no, l.account_id, l.side, l.amount, l.currency,
                coalesce(l.account_seq, r.account_seq),
                coalesce(l.balance_after, r.balance_after),
                l.business_date - date '2000-01-01',
                (extract(epoch FROM l.posted_at) * 1000000)::bigint, l.cause_id)
                ORDER BY l.line_no, l.business_date)
            FROM ledger.line AS l LEFT JOIN ledger.rolled_line AS r
                ON r.journal_id = l.journal_id AND r.line_no = l.line_no
                    AND r.business_date = l.business_date
            WHERE l.journal_id = j.id))::text
    FROM ledger.journal AS j WHERE j.id = p_id AND j.business_date = p_date;
$$;

-- Whether the proof still waits for its result. Until the transaction ends, nobody else can
-- finish it, so that its events are written once.
CREATE FUNCTION ledger.take_proof(p_number bigint) RETURNS boolean
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    PERFORM pg_advisory_xact_lock(7307, hashint8(p_number));
    RETURN EXISTS (SELECT FROM ledger.proof AS p
        WHERE p.number = p_number AND p.result = 'running');
END;
$$;

-- A closed day never changes, its totals neither (LED-084).
CREATE TRIGGER fixed_row BEFORE UPDATE OR DELETE ON ledger.day_total
    FOR EACH ROW EXECUTE FUNCTION kit.refuse_statement();
ALTER TABLE ledger.day_total ENABLE ALWAYS TRIGGER fixed_row;

CREATE INDEX unsealed_by_time ON ledger.unsealed (posted_at, journal_id);
CREATE INDEX pending_line_by_journal ON ledger.pending_line (journal_id);
CREATE UNIQUE INDEX block_by_root ON ledger.block (root);
CREATE INDEX day_closing ON ledger.day (business_date) WHERE state = 'closing';
CREATE INDEX proof_running ON ledger.proof (number) WHERE result = 'running';

GRANT EXECUTE ON FUNCTION ledger.journal_text(uuid, date) TO ledger_read, ledger_write;
GRANT EXECUTE ON FUNCTION ledger.take_proof(bigint) TO ledger_write;
