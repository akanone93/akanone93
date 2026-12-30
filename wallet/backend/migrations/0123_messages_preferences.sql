-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- Choices, addresses and limits. No name, number or address stands here: a push token and an
-- email code are sealed or hashed.

-- A row that would switch off every outside channel of security or money cannot be stored.
CREATE TABLE message.preference (
    party_id uuid NOT NULL,
    topic text NOT NULL CHECK (topic IN ('security', 'money', 'service', 'offers')),
    channels text[] NOT NULL CHECK (channels <@ ARRAY['inbox', 'push', 'sms', 'email', 'voice']),
    marketing_on boolean NOT NULL,
    lock_screen_detail boolean NOT NULL,
    cause_id uuid NOT NULL,
    PRIMARY KEY (party_id, topic),
    CHECK (topic <> 'security' OR channels && ARRAY['push', 'sms', 'email']),
    CHECK (topic <> 'money' OR channels && ARRAY['push', 'sms'])
);
SELECT kit.keep('message.preference', 'state');

CREATE TABLE message.preference_version (
    party_id uuid PRIMARY KEY,
    version bigint NOT NULL DEFAULT 0,
    cause_id uuid NOT NULL
);
SELECT kit.keep('message.preference_version', 'state');

-- One address for one device, and one device for one token.
CREATE TABLE message.push_address (
    device_id uuid PRIMARY KEY,
    party_id uuid NOT NULL,
    token bytea NOT NULL,
    token_hash bytea NOT NULL UNIQUE,
    platform text NOT NULL,
    failures int NOT NULL DEFAULT 0,
    at timestamptz NOT NULL DEFAULT transaction_timestamp(),
    cause_id uuid NOT NULL
);
CREATE INDEX push_address_party ON message.push_address (party_id, at);
SELECT kit.keep('message.push_address', 'passing');

CREATE TABLE message.email_state (
    party_id uuid PRIMARY KEY,
    address_hash bytea NOT NULL,
    confirmed_at timestamptz,
    code_hash bytea,
    code_expires_at timestamptz,
    tries_left int NOT NULL CHECK (tries_left >= 0),
    cause_id uuid NOT NULL
);
SELECT kit.keep('message.email_state', 'passing');

-- What was last known of a party, for an operation that must not ask another part.
CREATE TABLE message.party_fact (
    party_id uuid PRIMARY KEY,
    standing text NOT NULL,
    sms boolean NOT NULL,
    email boolean NOT NULL,
    cause_id uuid NOT NULL
);
SELECT kit.keep('message.party_fact', 'state');

CREATE TABLE message.offer_day (
    party_id uuid NOT NULL,
    day date NOT NULL,
    message_id uuid NOT NULL,
    cause_id uuid NOT NULL,
    PRIMARY KEY (party_id, day, message_id)
);
SELECT kit.keep('message.offer_day', 'history');

CREATE TABLE message.sms_spend (
    month date PRIMARY KEY,
    minor bigint NOT NULL CHECK (minor >= 0),
    alerted int NOT NULL DEFAULT 0,
    cause_id uuid NOT NULL
);
SELECT kit.keep('message.sms_spend', 'state');

CREATE FUNCTION message.register_push(
    p_party uuid, p_device uuid, p_token bytea, p_hash bytea, p_platform text) RETURNS void
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    PERFORM pg_advisory_xact_lock(7401, hashtext(encode(p_hash, 'hex')));
    DELETE FROM message.push_address a WHERE a.device_id = p_device OR a.token_hash = p_hash;
    INSERT INTO message.push_address (device_id, party_id, token, token_hash, platform)
    VALUES (p_device, p_party, p_token, p_hash, p_platform);
END $$;

-- A permanent error of the provider; at the limit the address goes.
CREATE FUNCTION message.push_failed(p_device uuid, p_limit int) RETURNS void
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    UPDATE message.push_address a SET failures = a.failures + 1 WHERE a.device_id = p_device;
    DELETE FROM message.push_address a WHERE a.device_id = p_device AND a.failures >= p_limit;
END $$;

-- Whether this offer is within the number of a day; a message counts once.
CREATE FUNCTION message.take_offer(p_party uuid, p_day date, p_message uuid, p_limit int)
RETURNS boolean LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    PERFORM pg_advisory_xact_lock(7402, hashtext(p_party::text));
    IF EXISTS (SELECT FROM message.offer_day o
               WHERE o.party_id = p_party AND o.day = p_day AND o.message_id = p_message) THEN
        RETURN true;
    END IF;
    IF (SELECT count(*) FROM message.offer_day o
        WHERE o.party_id = p_party AND o.day = p_day) >= p_limit THEN
        RETURN false;
    END IF;
    INSERT INTO message.offer_day (party_id, day, message_id)
    VALUES (p_party, p_day, p_message);
    RETURN true;
END $$;

-- Adds what an SMS cost and names the share of the budget that is newly reached: 0, 80, 100.
CREATE FUNCTION message.spend(p_minor bigint, p_budget bigint) RETURNS int
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    v_month date := date_trunc('month', transaction_timestamp() AT TIME ZONE 'UTC');
    s message.sms_spend%ROWTYPE;
    v_level int;
BEGIN
    INSERT INTO message.sms_spend AS t (month, minor) VALUES (v_month, p_minor)
    ON CONFLICT (month) DO UPDATE SET minor = t.minor + p_minor RETURNING * INTO s;
    v_level := CASE WHEN p_budget IS NULL THEN 0 WHEN s.minor >= p_budget THEN 100
        WHEN s.minor::numeric * 5 >= p_budget::numeric * 4 THEN 80 ELSE 0 END;
    IF v_level <= s.alerted THEN
        RETURN 0;
    END IF;
    UPDATE message.sms_spend t SET alerted = v_level WHERE t.month = v_month;
    RETURN v_level;
END $$;

-- Every entry of an email code counts, also a right one; true if it may confirm.
CREATE FUNCTION message.try_email(p_party uuid, p_hash bytea) RETURNS boolean
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    e message.email_state%ROWTYPE;
BEGIN
    SELECT s.* INTO e FROM message.email_state s WHERE s.party_id = p_party FOR UPDATE;
    IF NOT FOUND OR e.code_hash IS NULL OR e.tries_left = 0
        OR e.code_expires_at <= transaction_timestamp() THEN
        RETURN false;
    END IF;
    UPDATE message.email_state s SET tries_left = s.tries_left - 1 WHERE s.party_id = p_party;
    RETURN e.code_hash = p_hash;
END $$;

REVOKE ALL ON FUNCTION message.register_push(uuid, uuid, bytea, bytea, text),
    message.push_failed(uuid, int), message.take_offer(uuid, date, uuid, int),
    message.spend(bigint, bigint), message.try_email(uuid, bytea) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION message.register_push(uuid, uuid, bytea, bytea, text),
    message.push_failed(uuid, int), message.take_offer(uuid, date, uuid, int),
    message.spend(bigint, bigint), message.try_email(uuid, bytea) TO message_write;
