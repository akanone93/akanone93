-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- The ledger: an old month on cheaper storage (LED-091). The parts of the month stay parts of
-- their tables, with their indexes and guards, so that every operation and the proof read them
-- as before; only the place on disk is another one.

-- Moves the month of a date to a tablespace. Only the owner of the tables runs it. The month is
-- over and each of its days is closed, so nobody writes to it; a reader in the way makes the
-- move fail as a whole after a moment, and it is run again.
CREATE FUNCTION ledger.move_month(p_date date, p_place name) RETURNS integer
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp SET lock_timeout = '2s' AS $$
DECLARE
    first_day date := date_trunc('month', p_date)::date;
    next_month date := (date_trunc('month', p_date) + interval '1 month')::date;
    part record;
    moved integer := 0;
BEGIN
    IF NOT EXISTS (SELECT FROM ledger.day AS d
            WHERE d.business_date >= first_day AND d.business_date < next_month)
        OR NOT EXISTS (SELECT FROM ledger.day AS d
            WHERE d.state = 'open' AND d.business_date >= next_month)
        OR EXISTS (SELECT FROM ledger.day AS d
            WHERE d.business_date < next_month AND d.state <> 'closed') THEN
        RAISE EXCEPTION 'this month is not closed'
            USING ERRCODE = 'check_violation', CONSTRAINT = 'month_closed';
    END IF;
    FOR part IN
        SELECT c.oid::regclass AS name, c.relkind = 'i' AS is_index
        FROM pg_inherits AS i
        JOIN pg_class AS t ON t.oid = i.inhrelid
        JOIN pg_class AS c ON c.oid = t.oid
            OR c.oid IN (SELECT x.indexrelid FROM pg_index AS x WHERE x.indrelid = t.oid)
        WHERE i.inhparent IN ('ledger.journal'::regclass, 'ledger.line'::regclass,
                'ledger.rolled_line'::regclass, 'ledger.block_journal'::regclass,
                'ledger.day_balance'::regclass)
            AND right(t.relname, 8) = to_char(first_day, '_YYYY_MM')
        ORDER BY t.relname, is_index, c.relname
    LOOP
        EXECUTE format('ALTER %s %s SET TABLESPACE %I',
            CASE WHEN part.is_index THEN 'INDEX' ELSE 'TABLE' END, part.name, p_place);
        moved := moved + 1;
    END LOOP;
    RETURN moved;
END;
$$;
COMMENT ON FUNCTION ledger.move_month IS 'Moves a closed month to another tablespace; it stays readable and proven.';
REVOKE EXECUTE ON FUNCTION ledger.move_month(date, name) FROM PUBLIC;
