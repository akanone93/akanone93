-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- Schema and roles. Each table that follows is registered with kit.keep, which
-- gives the rights of the roles; rules that protect money are constraints here.

SELECT kit.add_module('operations');
SELECT kit.add_part('operations', '{operations}', '{}');

-- Declared links of staff to parties: their own, a relative's (OPS-017). Only added.
CREATE TABLE operations.staff_link (
    id uuid PRIMARY KEY,
    person_id text NOT NULL,
    party_id text NOT NULL,
    kind text NOT NULL CHECK (kind IN ('own', 'relative')),
    unit text NOT NULL CHECK (unit <> ''),
    from_at timestamptz NOT NULL,
    until_at timestamptz CHECK (until_at > from_at),
    cause_id uuid NOT NULL
);
CREATE INDEX staff_link_party ON operations.staff_link (party_id);
SELECT kit.keep('operations.staff_link', 'history');

-- One row for each search, never the value searched for (OPS-012).
CREATE TABLE operations.search (
    id uuid PRIMARY KEY,
    person_id text NOT NULL,
    kind text NOT NULL CHECK (kind IN ('phone', 'identity_number', 'wallet_number',
        'card_last_four', 'movement_reference', 'party_id')),
    daily_max integer NOT NULL CHECK (daily_max BETWEEN 20 AND 2000),
    at timestamptz NOT NULL,
    cause_id uuid NOT NULL
);
CREATE INDEX search_person_at ON operations.search (person_id, at);
SELECT kit.keep('operations.search', 'history');

-- The result of a search: how many entries, or the code of the refusal.
CREATE TABLE operations.search_result (
    search_id uuid PRIMARY KEY REFERENCES operations.search (id),
    results integer NOT NULL CHECK (results BETWEEN 0 AND 20),
    refusal text CHECK (refusal IN ('WLT-2507', 'WLT-2508')),
    cause_id uuid NOT NULL
);
SELECT kit.keep('operations.search_result', 'history');

-- Skips the row when the person has used up the day, whoever asks. The lock makes
-- searches of one person count one after the other; the time is the database's own.
CREATE FUNCTION operations.guard_search() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    PERFORM pg_advisory_xact_lock(7380, hashtext(NEW.person_id));
    NEW.at := transaction_timestamp();
    IF (SELECT count(*) FROM operations.search AS s
        WHERE s.person_id = NEW.person_id
          AND s.at >= date_trunc('day', NEW.at, 'UTC')) >= NEW.daily_max THEN
        RETURN NULL;
    END IF;
    RETURN NEW;
END $$;
CREATE TRIGGER guard_search BEFORE INSERT ON operations.search
    FOR EACH ROW EXECUTE FUNCTION operations.guard_search();
