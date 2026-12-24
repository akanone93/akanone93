-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- Own copies of the signed lists. The program checks the signatures of every entry before it
-- writes it here; what has ended never comes back.

-- One transaction at a time changes the lists. The two numbers keep it apart from the locks of
-- persons, which have one.
CREATE FUNCTION pin.lock_lists() RETURNS void
    LANGUAGE sql VOLATILE
    SET search_path = pg_catalog
AS $$ SELECT pg_advisory_xact_lock(1, 1) $$;

-- Every entry that was taken, by the hash of its content.
CREATE TABLE pin.entry (
    hash       bytea CHECK (octet_length(hash) = 32) PRIMARY KEY,
    list       text NOT NULL
               CHECK (list IN ('staff_key', 'confirmer', 'connector_key', 'stop', 'setting',
                              'staff_key_list')),
    applied_at timestamptz NOT NULL
);

-- The lists of the key ceremonies that were taken, so that each follows the one before.
CREATE TABLE pin.staff_list (
    n            bigint PRIMARY KEY CHECK (n > 0),
    payload_hash bytea CHECK (octet_length(payload_hash) = 32) NOT NULL
);

CREATE FUNCTION pin.keep_list_order() RETURNS trigger
    LANGUAGE plpgsql SET search_path = pg_catalog
AS $$
BEGIN
    IF NEW.n <> (SELECT coalesce(max(n), 0) + 1 FROM pin.staff_list) THEN
        RAISE EXCEPTION 'a list follows the one before' USING ERRCODE = 'check_violation';
    END IF;
    RETURN NEW;
END
$$;

CREATE TRIGGER keep_list_order BEFORE INSERT ON pin.staff_list
    FOR EACH ROW EXECUTE FUNCTION pin.keep_list_order();

CREATE TABLE pin.staff_key (
    credential  text PRIMARY KEY CHECK (credential <> ''),
    staff_id    text CHECK (staff_id ~ '^stf_[0-7][0-9a-hjkmnp-tv-z]{25}$') NOT NULL,
    public      bytea NOT NULL CHECK (octet_length(public) = 65),
    rights      text[] NOT NULL,
    valid_from  timestamptz NOT NULL,
    valid_until timestamptz NOT NULL CHECK (valid_until > valid_from),
    ended_at    timestamptz
);
CREATE INDEX staff_key_of_person ON pin.staff_key (staff_id);

CREATE TABLE pin.confirmer (
    approval_key bytea CHECK (octet_length(approval_key) = 32) PRIMARY KEY,
    party_id     text CHECK (party_id ~ '^pty_[0-7][0-9a-hjkmnp-tv-z]{25}$') NOT NULL,
    ended_at     timestamptz
);

CREATE TABLE pin.connector_key (
    kid      text PRIMARY KEY CHECK (kid <> ''),
    alg      text NOT NULL CHECK (alg IN ('ES256', 'EdDSA')),
    issuer   text NOT NULL CHECK (issuer <> ''),
    public   bytea NOT NULL UNIQUE CHECK (octet_length(public) IN (32, 65)),
    ended_at timestamptz
);

CREATE TABLE pin.stop (
    stop_id   text PRIMARY KEY CHECK (stop_id ~ '^stp_[0-7][0-9a-hjkmnp-tv-z]{25}$'),
    number    bigint NOT NULL UNIQUE CHECK (number >= 0),
    action    text NOT NULL CHECK (action IN ('stop', 'tighten', 'lift')),
    scope     text NOT NULL CHECK (scope <> ''),
    level     text CHECK (level IN ('normal', 'tightened', 'safe', 'read_only', 'closed')),
    until     timestamptz,
    CHECK ((level IS NOT NULL) = (scope = 'cell'))
);
CREATE INDEX stop_by_scope ON pin.stop (scope, number DESC);

CREATE TABLE pin.setting (
    name       text NOT NULL CHECK (name ~ '^identity\.[a-zA-Z]+$'),
    version    bigint NOT NULL CHECK (version > 0),
    value      text[] NOT NULL CHECK (cardinality(value) > 0),
    applied_at timestamptz NOT NULL,
    PRIMARY KEY (name, version)
);

CREATE FUNCTION pin.keep_ended() RETURNS trigger
    LANGUAGE plpgsql SET search_path = pg_catalog
AS $$
BEGIN
    IF OLD.ended_at IS NOT NULL OR NEW.ended_at IS NULL THEN
        RAISE EXCEPTION 'an entry ends for good' USING ERRCODE = 'check_violation';
    END IF;
    RETURN NEW;
END
$$;
CREATE TRIGGER keep_ended BEFORE UPDATE ON pin.staff_key
    FOR EACH ROW EXECUTE FUNCTION pin.keep_ended();
CREATE TRIGGER keep_ended BEFORE UPDATE ON pin.confirmer
    FOR EACH ROW EXECUTE FUNCTION pin.keep_ended();
CREATE TRIGGER keep_ended BEFORE UPDATE ON pin.connector_key
    FOR EACH ROW EXECUTE FUNCTION pin.keep_ended();

REVOKE ALL ON ALL TABLES IN SCHEMA pin FROM PUBLIC;
REVOKE ALL ON FUNCTION pin.keep_ended(), pin.lock_lists(),
    pin.keep_list_order() FROM PUBLIC;
GRANT EXECUTE ON FUNCTION pin.lock_lists() TO wallet_pin;
GRANT SELECT, INSERT ON pin.entry, pin.staff_key, pin.confirmer, pin.connector_key, pin.stop,
    pin.setting, pin.staff_list TO wallet_pin;
GRANT UPDATE (ended_at) ON pin.staff_key, pin.confirmer, pin.connector_key TO wallet_pin;
