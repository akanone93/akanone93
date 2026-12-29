-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- MIG-062..068: which system leads for a customer. A party has one row, so one leading system.
CREATE TABLE migration.switch (
    cause_id uuid NOT NULL,
    party_id    text    PRIMARY KEY,
    row_id      uuid    NOT NULL UNIQUE,
    state       text    NOT NULL CHECK (state IN ('old_leading', 'switching', 'new_leading', 'closed_old')),
    attempt     uuid,
    since_ms    bigint  NOT NULL,
    switched_ms bigint,
    back_until_ms bigint,
    going_back  boolean NOT NULL DEFAULT false,
    told        boolean NOT NULL DEFAULT true,
    CHECK (state NOT IN ('new_leading', 'closed_old')
        OR (switched_ms IS NOT NULL AND back_until_ms IS NOT NULL)),
    CHECK (NOT going_back OR state = 'new_leading')
);
CREATE INDEX switch_open ON migration.switch (party_id) WHERE NOT told OR going_back OR state = 'switching';
CREATE INDEX switch_back ON migration.switch (back_until_ms) WHERE state = 'new_leading';
SELECT kit.keep('migration.switch', 'state');

CREATE FUNCTION migration.guard_switch() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    now_ms bigint := (extract(epoch FROM transaction_timestamp()) * 1000)::bigint;
BEGIN
    IF TG_OP = 'INSERT' THEN
        IF NEW.state <> 'old_leading' THEN
            RAISE EXCEPTION 'the old system leads first' USING ERRCODE = 'WC003';
        END IF;
    ELSIF (NEW.party_id, NEW.row_id) IS DISTINCT FROM (OLD.party_id, OLD.row_id) OR (NEW.state <> OLD.state AND (OLD.state, NEW.state) NOT IN (
        ('old_leading', 'switching'), ('switching', 'new_leading'), ('switching', 'old_leading'),
        ('new_leading', 'old_leading'), ('new_leading', 'closed_old'))) THEN
        RAISE EXCEPTION 'no such transition of a switch' USING ERRCODE = 'WC003';
    ELSIF OLD.state = 'new_leading' AND NEW.state = 'old_leading'
        AND (NOT OLD.going_back OR OLD.back_until_ms < now_ms - 60000) THEN
        RAISE EXCEPTION 'the way back is over' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END $$;
CREATE TRIGGER guard_switch BEFORE INSERT OR UPDATE ON migration.switch
    FOR EACH ROW EXECUTE FUNCTION migration.guard_switch();

-- What was announced once (MIG-068).
CREATE TABLE migration.notice (
    cause_id uuid NOT NULL,
    mark  text   PRIMARY KEY,
    at_ms bigint NOT NULL
);
SELECT kit.keep('migration.notice', 'history');
