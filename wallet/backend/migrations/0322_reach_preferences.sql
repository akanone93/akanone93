-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- All preferences of a customer (reach.md §2.2) and the first answer of each key. No operation
-- could write the table of 0321, so it holds no row anywhere and is made anew: its rows must be
-- removable when a customer is closed (RCH-082), and only the function below removes them.

DROP TABLE reach.preference;

CREATE TABLE reach.preference (
    party_id uuid PRIMARY KEY,
    mode text NOT NULL DEFAULT 'standard' CHECK (mode IN ('standard', 'simple')),
    light text NOT NULL DEFAULT 'auto' CHECK (light IN ('auto', 'on', 'off')),
    calendar text NOT NULL DEFAULT 'local' CHECK (calendar IN ('local', 'gregorian')),
    read_aloud boolean NOT NULL DEFAULT false,
    speak_pin_digits boolean NOT NULL DEFAULT false,
    ussd text CHECK (ussd IN ('on', 'off')),
    version bigint NOT NULL DEFAULT 1 CHECK (version > 0),
    updated_at timestamptz NOT NULL DEFAULT date_trunc('milliseconds', clock_timestamp()),
    cause_id uuid NOT NULL
);
SELECT kit.keep('reach.preference', 'passing');
REVOKE DELETE ON reach.preference FROM reach_write;

-- A change is one step of the version, of the same person.
CREATE FUNCTION reach.guard_preference() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF NEW.party_id <> OLD.party_id OR NEW.version <> OLD.version + 1 THEN
        RAISE EXCEPTION 'preference changes one version at a time' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER reach_guard BEFORE UPDATE ON reach.preference
    FOR EACH ROW EXECUTE FUNCTION reach.guard_preference();
ALTER TABLE reach.preference ENABLE ALWAYS TRIGGER reach_guard;

-- Class of advisory locks: 7320 one key.
CREATE TABLE reach.answer (
    caller text NOT NULL CHECK (caller ~ '^[A-Za-z0-9_.:-]{1,100}$'),
    operation text NOT NULL CHECK (operation ~ '^[A-Za-z]{1,40}$'),
    key uuid NOT NULL,
    content text NOT NULL CHECK (content ~ '^[A-Za-z0-9_.:/+{}\[\]",=~-]+$'),
    answer text NOT NULL CHECK (answer ~ '^[A-Za-z0-9_.:/+{}\[\]",=~-]+$'),
    answered_at timestamptz NOT NULL DEFAULT date_trunc('milliseconds', clock_timestamp()),
    cause_id uuid NOT NULL,
    PRIMARY KEY (caller, operation, key)
);
SELECT kit.keep('reach.answer', 'passing');
REVOKE INSERT, UPDATE, DELETE ON reach.answer FROM reach_write;
CREATE INDEX answer_caller ON reach.answer (caller);

CREATE FUNCTION reach.take_key(
    p_caller text, p_operation text, p_key uuid, p_content text,
    OUT outcome text, OUT first_answer text
) LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    found reach.answer;
BEGIN
    PERFORM pg_advisory_xact_lock(7320, hashtext(p_caller || ' ' || p_operation || ' ' || p_key));
    SELECT r.* INTO found FROM reach.answer AS r
    WHERE r.caller = p_caller AND r.operation = p_operation AND r.key = p_key;
    outcome := CASE WHEN found.key IS NULL THEN 'NEW'
        WHEN found.content = p_content THEN 'SAME' ELSE 'KEY_REUSED' END;
    first_answer := CASE outcome WHEN 'SAME' THEN found.answer END;
END;
$$;

CREATE FUNCTION reach.keep_answer(
    p_caller text, p_operation text, p_key uuid, p_content text, p_answer text
) RETURNS text
LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    INSERT INTO reach.answer (caller, operation, key, content, answer)
    VALUES (p_caller, p_operation, p_key, p_content, p_answer)
    RETURNING 'DONE';
$$;

GRANT EXECUTE ON FUNCTION reach.take_key(text, text, uuid, text),
    reach.keep_answer(text, text, uuid, text, text) TO reach_write;
