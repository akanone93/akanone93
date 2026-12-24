-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- Persons, organisations, names, contacts, identity numbers and the history of fields
-- (PTY-001 to PTY-018). Every personal value is stored encrypted, every look-up runs over a
-- keyed hash, and no role writes a table: each change goes through a function that checks.
SELECT kit.add_module('party');
SELECT kit.add_part('people', '{party}', '{}');

CREATE TABLE party.party (
    id uuid PRIMARY KEY,
    kind text NOT NULL CHECK (kind IN ('person', 'organisation')),
    state text NOT NULL CHECK (state IN ('prospect', 'active', 'restricted', 'deceased',
        'closed', 'erased')),
    level text NOT NULL CHECK (level IN ('level0', 'level1', 'level2', 'level3')),
    language text CHECK (language ~ '^[A-Za-z0-9-]{2,35}$'),
    segment text CHECK (segment ~ '^[A-Za-z0-9_.:/+-]{1,100}$'),
    birth_precision text CHECK (birth_precision IN ('day', 'month', 'year')),
    findable boolean NOT NULL DEFAULT false,
    legal_hold boolean NOT NULL DEFAULT false,
    contact_key bytea CHECK (length(contact_key) BETWEEN 32 AND 512),
    protected_key bytea CHECK (length(protected_key) BETWEEN 32 AND 512),
    key_version integer NOT NULL CHECK (key_version > 0),
    residence bytea,
    dob bytea,
    gender bytea,
    dob_hash bytea CHECK (length(dob_hash) = 32),
    created_at timestamptz NOT NULL DEFAULT date_trunc('milliseconds', clock_timestamp()),
    etag bigint NOT NULL DEFAULT 1,
    cause_id uuid NOT NULL,
    CONSTRAINT party_erased_has_nothing CHECK (CASE WHEN state = 'erased'
        THEN num_nonnulls(contact_key, protected_key, residence, dob, gender, dob_hash,
            birth_precision) = 0
        ELSE contact_key IS NOT NULL AND protected_key IS NOT NULL END)
);
CREATE INDEX party_by_birth ON party.party (dob_hash);
CREATE INDEX party_by_key_version ON party.party (key_version, id) WHERE state <> 'erased';
SELECT kit.keep('party.party', 'state');

-- The ways of the states (parties.md §3.1), for every writer, also the owner of the schema.
CREATE FUNCTION party.check_party() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF TG_OP = 'INSERT' THEN
        IF NEW.state <> 'prospect' OR NEW.level <> 'level0' THEN
            RAISE EXCEPTION 'a party begins as a prospect' USING ERRCODE = 'check_violation';
        END IF;
        RETURN NEW;
    END IF;
    IF OLD.state = 'erased' OR NEW.id <> OLD.id OR NEW.kind <> OLD.kind THEN
        RAISE EXCEPTION 'this party does not change' USING ERRCODE = 'check_violation';
    END IF;
    IF NEW.state <> OLD.state AND (OLD.state, NEW.state) NOT IN (
        ('prospect', 'active'), ('prospect', 'erased'), ('prospect', 'closed'),
        ('active', 'restricted'), ('restricted', 'active'), ('active', 'deceased'),
        ('restricted', 'deceased'), ('closed', 'deceased'), ('active', 'closed'),
        ('restricted', 'closed'), ('closed', 'active'), ('deceased', 'closed'),
        ('closed', 'erased'))
    THEN
        RAISE EXCEPTION 'no such way between states' USING ERRCODE = 'check_violation';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER party_ways BEFORE INSERT OR UPDATE ON party.party
    FOR EACH ROW EXECUTE FUNCTION party.check_party();
ALTER TABLE party.party ENABLE ALWAYS TRIGGER party_ways;

CREATE TABLE party.name (
    party_id uuid NOT NULL REFERENCES party.party (id),
    script text NOT NULL CHECK (script IN ('latin', 'local')),
    given bytea,
    fathers bytea,
    grandfathers bytea,
    family bytea,
    display bytea,
    preferred bytea,
    verified boolean NOT NULL,
    source text,
    cause_id uuid NOT NULL,
    PRIMARY KEY (party_id, script)
);
SELECT kit.keep('party.name', 'passing');

CREATE TABLE party.name_part (
    party_id uuid NOT NULL REFERENCES party.party (id),
    part_hash bytea NOT NULL CHECK (length(part_hash) = 32),
    cause_id uuid NOT NULL,
    PRIMARY KEY (party_id, part_hash)
);
CREATE INDEX name_part_by_hash ON party.name_part (part_hash);
SELECT kit.keep('party.name_part', 'passing');

CREATE TABLE party.organisation (
    party_id uuid PRIMARY KEY REFERENCES party.party (id),
    legal_name bytea NOT NULL,
    trade_name bytea,
    registration_number bytea,
    registration_hash bytea CHECK (length(registration_hash) = 32),
    legal_form text,
    registration_date bytea,
    activity_code text,
    verified boolean NOT NULL,
    source text,
    cause_id uuid NOT NULL,
    CONSTRAINT organisation_number_has_hash
        CHECK ((registration_number IS NULL) = (registration_hash IS NULL))
);
CREATE INDEX organisation_by_registration ON party.organisation (registration_hash);
SELECT kit.keep('party.organisation', 'passing');

CREATE TABLE party.contact (
    id uuid PRIMARY KEY,
    party_id uuid NOT NULL REFERENCES party.party (id),
    type text NOT NULL CHECK (type IN ('phone', 'email', 'address')),
    value bytea NOT NULL,
    value_hash bytea CHECK (length(value_hash) = 32),
    state text NOT NULL CHECK (state IN ('pending', 'verified', 'replaced', 'removed')),
    method text CHECK (method IN ('otp', 'link', 'staff_document', 'register', 'import')),
    verified_at timestamptz,
    is_primary boolean NOT NULL,
    cause_id uuid NOT NULL,
    CONSTRAINT contact_hash CHECK ((type = 'address') = (value_hash IS NULL)),
    CONSTRAINT contact_proof CHECK (state <> 'verified' OR method IS NOT NULL)
);
CREATE INDEX contact_by_party ON party.contact (party_id);
CREATE INDEX contact_by_hash ON party.contact (value_hash, type);
CREATE UNIQUE INDEX contact_one_phone ON party.contact (value_hash)
    WHERE type = 'phone' AND state = 'verified';
CREATE UNIQUE INDEX contact_one_primary ON party.contact (party_id, type)
    WHERE is_primary AND state IN ('pending', 'verified');
SELECT kit.keep('party.contact', 'passing');

CREATE FUNCTION party.check_contact() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF NEW.party_id <> OLD.party_id OR NEW.type <> OLD.type OR (NEW.state <> OLD.state
        AND (OLD.state, NEW.state) NOT IN (('pending', 'verified'), ('pending', 'removed'),
            ('verified', 'replaced'), ('verified', 'removed')))
    THEN
        RAISE EXCEPTION 'no such way between states' USING ERRCODE = 'check_violation';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER contact_ways BEFORE UPDATE ON party.contact
    FOR EACH ROW EXECUTE FUNCTION party.check_contact();
ALTER TABLE party.contact ENABLE ALWAYS TRIGGER contact_ways;

CREATE TABLE party.identity_number (
    party_id uuid NOT NULL REFERENCES party.party (id),
    register text NOT NULL CHECK (register ~ '^[A-Za-z0-9_.:/+-]{1,100}$'),
    number bytea NOT NULL,
    number_hash bytea NOT NULL CHECK (length(number_hash) = 32),
    verified boolean NOT NULL,
    source text,
    verified_at timestamptz,
    cause_id uuid NOT NULL,
    PRIMARY KEY (party_id, register)
);
CREATE INDEX identity_number_by_hash ON party.identity_number (register, number_hash);
CREATE UNIQUE INDEX identity_number_one ON party.identity_number (register, number_hash)
    WHERE verified;
SELECT kit.keep('party.identity_number', 'passing');

CREATE TABLE party.restriction (
    party_id uuid NOT NULL REFERENCES party.party (id),
    source text NOT NULL CHECK (source IN ('risk', 'staff', 'court_order')),
    reason_code text NOT NULL CHECK (reason_code ~ '^[A-Za-z0-9_.:/+-]{1,100}$'),
    added_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    lifted_at timestamptz,
    cause_id uuid NOT NULL
);
CREATE INDEX restriction_by_party ON party.restriction (party_id);
CREATE UNIQUE INDEX restriction_open ON party.restriction (party_id, source, reason_code)
    WHERE lifted_at IS NULL;
SELECT kit.keep('party.restriction', 'passing');

-- old_value is the ciphertext as it stood in the column that the field names.
CREATE TABLE party.history (
    party_id uuid NOT NULL REFERENCES party.party (id),
    field text NOT NULL,
    old_value bytea,
    source text,
    actor text NOT NULL,
    at timestamptz NOT NULL DEFAULT clock_timestamp(),
    cause_id uuid NOT NULL
);
CREATE INDEX history_by_party ON party.history (party_id, field, at);
SELECT kit.keep('party.history', 'passing');

-- Every reading of personal data. It holds no personal value and outlives an erasure.
CREATE TABLE party.reading (
    party_id uuid NOT NULL REFERENCES party.party (id),
    operation text NOT NULL,
    principal text NOT NULL,
    purpose text,
    reason_code text NOT NULL,
    fields text[] NOT NULL,
    at timestamptz NOT NULL DEFAULT clock_timestamp(),
    cause_id uuid NOT NULL
);
CREATE INDEX reading_by_party ON party.reading (party_id, at);
SELECT kit.keep('party.reading', 'history');

REVOKE INSERT, UPDATE, DELETE ON ALL TABLES IN SCHEMA party FROM party_write;
