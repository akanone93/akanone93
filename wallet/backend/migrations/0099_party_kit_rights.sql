-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- 0090 takes every change of the tables of this schema from party_write, also of the tables that
-- the kit has added for it, so that no event, record, stop order or key of a request could be
-- written. This gives back on those tables alone what the kit itself had granted after its own
-- refusals; the tables of the parties stay as they were.
DO $$
DECLARE
    given record;
BEGIN
    FOR given IN
        SELECT * FROM (VALUES
            ('kit_requests', 'INSERT, UPDATE, DELETE'), ('kit_outbox', 'INSERT, UPDATE, DELETE'),
            ('kit_jobs', 'INSERT, UPDATE, DELETE'), ('kit_passes', 'INSERT, UPDATE, DELETE'),
            ('kit_records', 'INSERT, UPDATE, DELETE'), ('kit_subjects', 'INSERT, UPDATE'),
            ('kit_deliveries', 'INSERT, UPDATE'), ('kit_inbox', 'INSERT, UPDATE'),
            ('kit_chains', 'INSERT, UPDATE'), ('kit_heard', 'INSERT, UPDATE'),
            ('kit_orders', 'INSERT')
        ) AS t (name, rights)
        WHERE to_regclass('party.' || t.name) IS NOT NULL
    LOOP
        EXECUTE format('GRANT %s ON party.%I TO party_write', given.rights, given.name);
    END LOOP;
END;
$$;
