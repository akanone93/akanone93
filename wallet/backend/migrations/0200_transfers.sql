-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- Schema and roles. Each table that follows is registered with kit.keep, which
-- gives the rights of the roles; rules that protect money are constraints here.
-- No column holds a name, a phone number, an account number or free text.

SELECT kit.add_module('transfer');
SELECT kit.add_part('transfers', '{transfer}', '{}');

CREATE TABLE transfer.payee (
    cause_id uuid NOT NULL,
    id text PRIMARY KEY CHECK (id ~ '^pye_[0-9a-z]{26}$'),
    owner_party_id text NOT NULL CHECK (owner_party_id ~ '^pty_[0-9a-z]{26}$'),
    kind text NOT NULL CHECK (kind IN ('customer', 'wallet', 'bank_account', 'alias', 'abroad')),
    state text NOT NULL DEFAULT 'new' CHECK (state IN ('new', 'confirmed', 'removed', 'blocked')),
    value_hash bytea NOT NULL CHECK (octet_length(value_hash) = 32),
    target_party_id text CHECK (target_party_id ~ '^pty_[0-9a-z]{26}$'),
    target_wallet_id text CHECK (target_wallet_id ~ '^wal_[0-9a-z]{26}$'),
    external_ref text CHECK (external_ref ~ '^xac_[0-9a-z]{26}$'),
    bank_code text CHECK (bank_code ~ '^[A-Za-z0-9_]{1,35}$'),
    -- A full number never fits: no more than six digits stand in a row.
    masked text NOT NULL CHECK (masked !~ '[0-9]{7}' AND char_length(masked) <= 64),
    nickname_ref text CHECK (nickname_ref ~ '^nte_[0-9a-z]{26}$'),
    saved boolean NOT NULL,
    last_check_id uuid,
    first_paid_at timestamptz,
    last_paid_at timestamptz,
    payment_count integer NOT NULL DEFAULT 0 CHECK (payment_count >= 0),
    created_at timestamptz NOT NULL DEFAULT transaction_timestamp(),
    etag integer NOT NULL DEFAULT 1,
    CHECK (state <> 'confirmed' OR payment_count > 0),
    CHECK (kind <> 'customer' OR target_party_id IS NOT NULL),
    CHECK (kind <> 'wallet' OR target_wallet_id IS NOT NULL),
    CHECK (kind NOT IN ('bank_account', 'alias', 'abroad') OR external_ref IS NOT NULL)
);
SELECT kit.keep('transfer.payee', 'state');
-- One payee for each target among those not removed, also when two arrive at once.
CREATE UNIQUE INDEX payee_target ON transfer.payee (owner_party_id, value_hash)
    WHERE state <> 'removed';
CREATE INDEX payee_list ON transfer.payee (owner_party_id, id) WHERE state <> 'removed';
CREATE INDEX payee_known ON transfer.payee (target_party_id, owner_party_id)
    WHERE payment_count > 0;

-- Evidence of a name check: only added, never changed.
CREATE TABLE transfer.name_check (
    cause_id uuid NOT NULL,
    id uuid PRIMARY KEY,
    payee_id text NOT NULL REFERENCES transfer.payee (id),
    party_id text NOT NULL,
    result text NOT NULL
        CHECK (result IN ('match', 'close_match', 'no_match', 'not_possible', 'timeout')),
    checked_name_ref text CHECK (checked_name_ref ~ '^nte_[0-9a-z]{26}$'),
    returned_name_ref text CHECK (returned_name_ref ~ '^nte_[0-9a-z]{26}$'),
    returned_hash bytea CHECK (octet_length(returned_hash) = 32),
    target_hash bytea NOT NULL CHECK (octet_length(target_hash) = 32),
    name_hash bytea CHECK (octet_length(name_hash) = 32),
    checked_at timestamptz NOT NULL DEFAULT transaction_timestamp()
);
SELECT kit.keep('transfer.name_check', 'history');
CREATE INDEX name_check_payee ON transfer.name_check (payee_id);

CREATE FUNCTION transfer.guard_check() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF NOT EXISTS (SELECT 1 FROM transfer.payee p
        WHERE p.id = NEW.payee_id AND p.owner_party_id = NEW.party_id) THEN
        RAISE EXCEPTION 'a check is of an own payee' USING ERRCODE = 'WC003';
    END IF;
    NEW.checked_at := transaction_timestamp();
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard BEFORE INSERT ON transfer.name_check
    FOR EACH ROW EXECUTE FUNCTION transfer.guard_check();

-- What each quote was asked for, with the choice of the sender.
CREATE TABLE transfer.prepared (
    cause_id uuid NOT NULL,
    quote_id text PRIMARY KEY CHECK (quote_id ~ '^qte_[0-9a-z]{26}$'),
    party_id text NOT NULL CHECK (party_id ~ '^pty_[0-9a-z]{26}$'),
    payee_id text REFERENCES transfer.payee (id),
    check_id uuid REFERENCES transfer.name_check (id),
    confirmed boolean NOT NULL,
    movement_type text NOT NULL CHECK (movement_type ~ '^[a-z0-9_]{1,40}$'),
    amount bigint NOT NULL CHECK (amount > 0),
    currency text NOT NULL CHECK (currency ~ '^[A-Z]{3}$'),
    created_at timestamptz NOT NULL DEFAULT transaction_timestamp(),
    -- Only between own wallets and accounts is there no payee and no name check.
    CHECK ((payee_id IS NULL) = (movement_type IN ('own_transfer', 'fx_conversion', 'claim_transfer', 'remit_out'))),
    CHECK ((payee_id IS NULL) = (check_id IS NULL))
);
SELECT kit.keep('transfer.prepared', 'history');
CREATE INDEX prepared_payee ON transfer.prepared (payee_id);

CREATE FUNCTION transfer.guard_prepared() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    of_payee transfer.payee;
    seen text;
BEGIN
    NEW.created_at := transaction_timestamp();
    IF NEW.payee_id IS NULL THEN
        RETURN NEW;
    END IF;
    SELECT p.* INTO of_payee FROM transfer.payee p WHERE p.id = NEW.payee_id FOR UPDATE;
    IF of_payee.owner_party_id <> NEW.party_id OR of_payee.state NOT IN ('new', 'confirmed') THEN
        RAISE EXCEPTION 'the payee is not usable' USING ERRCODE = 'WC003';
    END IF;
    IF of_payee.last_check_id IS DISTINCT FROM NEW.check_id THEN
        RAISE EXCEPTION 'the check is not the current one' USING ERRCODE = 'WC003';
    END IF;
    SELECT c.result INTO seen FROM transfer.name_check c
    WHERE c.id = NEW.check_id AND c.payee_id = NEW.payee_id AND c.party_id = NEW.party_id;
    IF seen IS NULL OR (seen IN ('close_match', 'no_match') AND NOT NEW.confirmed) THEN
        RAISE EXCEPTION 'the name is not confirmed' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard BEFORE INSERT ON transfer.prepared
    FOR EACH ROW EXECUTE FUNCTION transfer.guard_prepared();

-- The movement of a quote, and that it completed; each once.
CREATE TABLE transfer.movement_link (
    cause_id uuid NOT NULL,
    quote_id text PRIMARY KEY REFERENCES transfer.prepared (quote_id),
    movement_id text NOT NULL UNIQUE CHECK (movement_id ~ '^mov_[0-9a-z]{26}$')
);
SELECT kit.keep('transfer.movement_link', 'history');

CREATE TABLE transfer.completed (
    cause_id uuid NOT NULL,
    quote_id text PRIMARY KEY REFERENCES transfer.movement_link (quote_id),
    completed_at timestamptz NOT NULL DEFAULT transaction_timestamp()
);
SELECT kit.keep('transfer.completed', 'history');

-- §3.1, and nothing else; changed details void the last check.
CREATE FUNCTION transfer.guard_payee() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF TG_OP = 'INSERT' THEN
        IF NEW.state <> 'new' OR NEW.payment_count <> 0 OR NEW.last_check_id IS NOT NULL
            OR NEW.first_paid_at IS NOT NULL OR NEW.last_paid_at IS NOT NULL THEN
            RAISE EXCEPTION 'a payee begins new' USING ERRCODE = 'WC003';
        END IF;
        NEW.created_at := transaction_timestamp();
        RETURN NEW;
    END IF;
    IF OLD.state = 'removed' OR NEW.id <> OLD.id OR NEW.owner_party_id <> OLD.owner_party_id
        OR NEW.kind <> OLD.kind OR NEW.value_hash <> OLD.value_hash
        OR NEW.created_at <> OLD.created_at THEN
        RAISE EXCEPTION 'this payee does not change so' USING ERRCODE = 'WC003';
    END IF;
    IF NEW.state <> OLD.state AND (OLD.state, NEW.state) NOT IN (('new', 'confirmed'),
        ('new', 'removed'), ('confirmed', 'new'), ('confirmed', 'removed'), ('new', 'blocked'),
        ('confirmed', 'blocked'), ('blocked', 'new')) THEN
        RAISE EXCEPTION 'not a step of a payee' USING ERRCODE = 'WC003';
    END IF;
    IF (NEW.target_party_id, NEW.target_wallet_id)
        IS DISTINCT FROM (OLD.target_party_id, OLD.target_wallet_id)
        AND (NEW.state <> 'new' OR NEW.last_check_id IS NOT NULL) THEN
        RAISE EXCEPTION 'changed details void the check' USING ERRCODE = 'WC003';
    END IF;
    IF NEW.last_check_id IS NOT NULL AND NEW.last_check_id IS DISTINCT FROM OLD.last_check_id
        AND NOT EXISTS (SELECT 1 FROM transfer.name_check c
            WHERE c.id = NEW.last_check_id AND c.payee_id = NEW.id) THEN
        RAISE EXCEPTION 'the check is of another payee' USING ERRCODE = 'WC003';
    END IF;
    IF NEW.payment_count <> OLD.payment_count AND NEW.payment_count <> (
        SELECT count(*) FROM transfer.prepared p
        JOIN transfer.completed c ON c.quote_id = p.quote_id WHERE p.payee_id = NEW.id) THEN
        RAISE EXCEPTION 'only completed movements count' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard BEFORE INSERT OR UPDATE ON transfer.payee
    FOR EACH ROW EXECUTE FUNCTION transfer.guard_payee();

CREATE TABLE transfer.preference (
    cause_id uuid NOT NULL,
    party_id text PRIMARY KEY CHECK (party_id ~ '^pty_[0-9a-z]{26}$'),
    instant_out boolean NOT NULL DEFAULT true,
    findable_by text CHECK (findable_by IN ('everyone', 'known', 'nobody'))
);
SELECT kit.keep('transfer.preference', 'state');

CREATE TABLE transfer.sender_block (
    cause_id uuid NOT NULL,
    party_id text NOT NULL,
    blocked_party_id text NOT NULL,
    PRIMARY KEY (party_id, blocked_party_id)
);
SELECT kit.keep('transfer.sender_block', 'passing');

-- One row for each value that a party looked up; the values are keyed hashes.
CREATE TABLE transfer.lookup (
    cause_id uuid NOT NULL,
    party_id text NOT NULL,
    value_hash bytea NOT NULL CHECK (octet_length(value_hash) = 32),
    looked_at timestamptz NOT NULL DEFAULT transaction_timestamp()
);
SELECT kit.keep('transfer.lookup', 'history');
CREATE INDEX lookup_recent ON transfer.lookup (party_id, looked_at);

CREATE FUNCTION transfer.guard_lookup() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    NEW.looked_at := transaction_timestamp();
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard BEFORE INSERT ON transfer.lookup
    FOR EACH ROW EXECUTE FUNCTION transfer.guard_lookup();

-- Counts a look-up of a value against the limits for the last hour and day. A value that
-- was counted in the last hour is free. The lock makes look-ups side by side queue.
CREATE FUNCTION transfer.count_lookup(p_party text, p_hash bytea, p_hour bigint, p_day bigint,
    OUT allowed boolean, OUT counted bigint)
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    in_hour bigint;
    in_day bigint;
    seen_hour boolean;
    seen_day boolean;
BEGIN
    PERFORM pg_advisory_xact_lock(7520, hashtext(p_party));
    SELECT count(DISTINCT l.value_hash),
        count(DISTINCT l.value_hash) FILTER (WHERE l.looked_at > now() - interval '1 hour'),
        coalesce(bool_or(l.value_hash = p_hash), false),
        coalesce(bool_or(l.value_hash = p_hash AND l.looked_at > now() - interval '1 hour'), false)
    INTO in_day, in_hour, seen_day, seen_hour
    FROM transfer.lookup l WHERE l.party_id = p_party AND l.looked_at > now() - interval '1 day';
    allowed := true;
    counted := in_hour;
    IF seen_hour THEN
        RETURN;
    END IF;
    IF in_hour >= p_hour OR (NOT seen_day AND in_day >= p_day) THEN
        allowed := false;
        counted := CASE WHEN in_hour >= p_hour THEN in_hour ELSE in_day END + 1;
        RETURN;
    END IF;
    INSERT INTO transfer.lookup (party_id, value_hash) VALUES (p_party, p_hash);
    counted := in_hour + 1;
END;
$$;
GRANT EXECUTE ON FUNCTION transfer.count_lookup(text, bytea, bigint, bigint) TO transfer_write;

-- One answer for each key; the content of a request stands here only as a keyed hash.
CREATE TABLE transfer.request_key (
    cause_id uuid NOT NULL,
    caller text NOT NULL,
    operation text NOT NULL,
    key uuid NOT NULL,
    content_hash bytea NOT NULL CHECK (octet_length(content_hash) = 32),
    answer text,
    PRIMARY KEY (caller, operation, key)
);
SELECT kit.keep('transfer.request_key', 'state');

CREATE FUNCTION transfer.guard_key() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF OLD.answer IS NOT NULL OR NEW.content_hash <> OLD.content_hash OR NEW.key <> OLD.key
        OR NEW.caller <> OLD.caller OR NEW.operation <> OLD.operation THEN
        RAISE EXCEPTION 'the first answer of a key stays' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard BEFORE UPDATE ON transfer.request_key
    FOR EACH ROW EXECUTE FUNCTION transfer.guard_key();
