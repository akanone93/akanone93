-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- Contacts of a phone, outside accounts and private texts (PTY-080 to PTY-083, PTY-100 to
-- PTY-107).

-- What `consent` says about `contacts_matching`.
CREATE TABLE party.matching_consent (
    party_id uuid PRIMARY KEY REFERENCES party.party (id),
    in_force boolean NOT NULL,
    cause_id uuid NOT NULL
);
SELECT kit.keep('party.matching_consent', 'passing');

-- The distinct keyed hashes of one day and nothing else (PTY-083).
CREATE TABLE party.match_count (
    party_id uuid NOT NULL REFERENCES party.party (id),
    day date NOT NULL,
    hash bytea NOT NULL CHECK (length(hash) = 32),
    cause_id uuid NOT NULL,
    PRIMARY KEY (party_id, day, hash)
);
CREATE INDEX match_count_by_day ON party.match_count (day);
SELECT kit.keep('party.match_count', 'passing');

CREATE TABLE party.external_account (
    id uuid PRIMARY KEY,
    owner_id uuid NOT NULL REFERENCES party.party (id),
    module text NOT NULL,
    purpose text NOT NULL,
    kind text NOT NULL CHECK (kind IN ('bank_account', 'wallet_abroad', 'cash_pickup', 'alias',
        'biller_reference')),
    name bytea,
    address bytea,
    country text CHECK (country ~ '^[A-Z]{2}$'),
    institution text,
    number bytea,
    details_hash bytea NOT NULL CHECK (length(details_hash) = 32),
    cause_id uuid NOT NULL
);
CREATE UNIQUE INDEX external_account_one
    ON party.external_account (owner_id, module, details_hash);
SELECT kit.keep('party.external_account', 'passing');

CREATE TABLE party.note (
    id uuid PRIMARY KEY,
    owner_id uuid NOT NULL REFERENCES party.party (id),
    module text NOT NULL,
    purpose text NOT NULL,
    kind text NOT NULL CHECK (kind IN ('transfer_note', 'reason', 'case_text', 'invoice_text',
        'label')),
    text bytea NOT NULL,
    expires_at timestamptz,
    cause_id uuid NOT NULL
);
CREATE INDEX note_by_owner ON party.note (owner_id);
CREATE INDEX note_by_expiry ON party.note (expires_at) WHERE expires_at IS NOT NULL;
SELECT kit.keep('party.note', 'passing');

CREATE FUNCTION party.set_matching_consent(p_party uuid, p_in_force boolean) RETURNS void
LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    INSERT INTO party.matching_consent (party_id, in_force) VALUES (p_party, p_in_force)
        ON CONFLICT (party_id) DO UPDATE SET in_force = excluded.in_force;
$$;

-- Outcomes: done, limit. One call of a person at a time, so that calls side by side cannot
-- pass the limit together.
CREATE FUNCTION party.count_matches(p_party uuid, p_day text, p_hashes bytea[], p_max bigint)
RETURNS text LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    today date := p_day::date;
BEGIN
    PERFORM pg_advisory_xact_lock(7393, hashtext(p_party::text));
    DELETE FROM party.match_count WHERE party_id = p_party AND day < today;
    IF (SELECT count(*) FROM (
            SELECT m.hash FROM party.match_count AS m
                WHERE m.party_id = p_party AND m.day = today
            UNION SELECT unnest(p_hashes)) AS all_of_today) > p_max
    THEN
        RETURN 'limit';
    END IF;
    INSERT INTO party.match_count (party_id, day, hash)
        SELECT DISTINCT p_party, today, h FROM unnest(p_hashes) AS h
        ON CONFLICT (party_id, day, hash) DO NOTHING;
    RETURN 'done';
END;
$$;

-- The same details of the same owner keep their first ID (PTY-102). The answer is one ID for
-- each entry in the order given. A place is the country and the institution with a space
-- between.
CREATE FUNCTION party.put_accounts(
    p_owner uuid, p_stored_by text, p_ids uuid[], p_kinds text[], p_names bytea[],
    p_addresses bytea[], p_places text[], p_numbers bytea[], p_details bytea[],
    p_purpose text) RETURNS TABLE (id uuid)
LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    INSERT INTO party.external_account (id, owner_id, module, purpose, kind, name, address,
            country, institution, number, details_hash)
        SELECT u.id, p_owner, p_stored_by, p_purpose, u.kind, u.name, u.address,
            nullif(split_part(u.place, ' ', 1), ''), nullif(split_part(u.place, ' ', 2), ''),
            u.number, u.details
        FROM unnest(p_ids, p_kinds, p_names, p_addresses, p_places, p_numbers, p_details)
            AS u (id, kind, name, address, place, number, details)
        ON CONFLICT (owner_id, module, details_hash) DO NOTHING;
    SELECT a.id
        FROM unnest(p_details) WITH ORDINALITY AS u (details, place)
        JOIN party.external_account AS a ON a.owner_id = p_owner AND a.module = p_stored_by
            AND a.details_hash = u.details
        ORDER BY u.place;
$$;

CREATE FUNCTION party.put_notes(
    p_owner uuid, p_stored_by text, p_purpose text, p_ids uuid[], p_kinds text[],
    p_texts bytea[], p_expires text[]) RETURNS void
LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    INSERT INTO party.note (id, owner_id, module, purpose, kind, text, expires_at)
        SELECT u.id, p_owner, p_stored_by, p_purpose, u.kind, u.text,
            nullif(u.expires, '')::timestamptz
        FROM unnest(p_ids, p_kinds, p_texts, p_expires) AS u (id, kind, text, expires);
$$;

-- Deletes only what the module itself stored.
CREATE FUNCTION party.delete_private(p_module text, p_accounts uuid[], p_notes uuid[])
RETURNS TABLE (id uuid)
LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    WITH accounts AS (
        DELETE FROM party.external_account AS a
            WHERE a.id = ANY (p_accounts) AND a.module = p_module RETURNING a.id),
    notes AS (
        DELETE FROM party.note AS n
            WHERE n.id = ANY (p_notes) AND n.module = p_module RETURNING n.id)
    SELECT a.id FROM accounts AS a UNION ALL SELECT n.id FROM notes AS n;
$$;

-- What has expired: texts at their time, the counters after their day.
CREATE FUNCTION party.drop_private(p_now text, p_day text) RETURNS void
LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    DELETE FROM party.note WHERE expires_at <= p_now::timestamptz;
    DELETE FROM party.match_count WHERE day < p_day::date;
$$;

CREATE FUNCTION party.clear_private_data() RETURNS trigger
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    DELETE FROM party.external_account WHERE owner_id = NEW.id;
    DELETE FROM party.note WHERE owner_id = NEW.id;
    DELETE FROM party.match_count WHERE party_id = NEW.id;
    DELETE FROM party.matching_consent WHERE party_id = NEW.id;
    RETURN NULL;
END;
$$;
CREATE TRIGGER party_clear_private AFTER UPDATE ON party.party
    FOR EACH ROW WHEN (NEW.state = 'erased')
    EXECUTE FUNCTION party.clear_private_data();
ALTER TABLE party.party ENABLE ALWAYS TRIGGER party_clear_private;

REVOKE INSERT, UPDATE, DELETE ON party.matching_consent, party.match_count,
    party.external_account, party.note FROM party_write;
REVOKE EXECUTE ON FUNCTION party.set_matching_consent(uuid, boolean),
    party.count_matches(uuid, text, bytea[], bigint),
    party.put_accounts(uuid, text, uuid[], text[], bytea[], bytea[], text[], bytea[], bytea[],
        text),
    party.put_notes(uuid, text, text, uuid[], text[], bytea[], text[]),
    party.delete_private(text, uuid[], uuid[]), party.drop_private(text, text) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION party.set_matching_consent(uuid, boolean),
    party.count_matches(uuid, text, bytea[], bigint),
    party.put_accounts(uuid, text, uuid[], text[], bytea[], bytea[], text[], bytea[], bytea[],
        text),
    party.put_notes(uuid, text, text, uuid[], text[], bytea[], text[]),
    party.delete_private(text, uuid[], uuid[]), party.drop_private(text, text) TO party_write;
