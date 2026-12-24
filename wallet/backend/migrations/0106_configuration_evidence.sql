-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- Evidence that a part checks itself (CFG-044, 047, 051): the clearing of an emergency switch
-- and the statement that a release was active in `test`. Each stop of a feature has a number
-- of its own, so that the signatures of one stop never clear another. The database holds what
-- it can prove: two signers, the order of the numbers, no clearing without signatures.
ALTER TABLE config.feature_state
    ADD COLUMN number bigint NOT NULL DEFAULT 1 CHECK (number > 0),
    ADD COLUMN change_id uuid,
    ADD COLUMN asked_by text CHECK (asked_by ~ '^stf_[0-9a-hjkmnp-tv-z]{26}$'),
    ADD COLUMN asked_second text CHECK (asked_second ~ '^stf_[0-9a-hjkmnp-tv-z]{26}$'),
    ADD COLUMN asked_reason text CHECK (length(asked_reason) BETWEEN 1 AND 500),
    ADD COLUMN asked_at timestamptz,
    ADD CONSTRAINT feature_change_whole CHECK (
        num_nonnulls(change_id, asked_by, asked_second, asked_reason, asked_at) IN (0, 5)
        AND asked_second <> asked_by);
CREATE INDEX feature_asked ON config.feature_state (name)
    WHERE change_id IS NOT NULL AND emergency_off;

CREATE TABLE config.switch_signature (
    name text NOT NULL REFERENCES config.feature_state (name),
    number bigint NOT NULL,
    signer text NOT NULL CHECK (signer ~ '^stf_[0-9a-hjkmnp-tv-z]{26}$'),
    key_id text NOT NULL CHECK (length(key_id) BETWEEN 1 AND 64),
    signature bytea NOT NULL CHECK (length(signature) BETWEEN 1 AND 1024),
    signed_at timestamptz NOT NULL,
    cause_id uuid NOT NULL,
    PRIMARY KEY (name, number, signer)
);
SELECT kit.keep('config.switch_signature', 'history');
REVOKE INSERT ON config.switch_signature FROM config_write;

-- Keeps one signature of the clearing that is asked for now, never that of who asked.
CREATE FUNCTION config.sign_switch(p_name text, p_number bigint, p_change uuid, p_signer text,
    p_key text, p_signature bytea, p_signed_at timestamptz)
RETURNS bigint LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    INSERT INTO config.switch_signature (name, number, signer, key_id, signature, signed_at)
    SELECT f.name, f.number, p_signer, p_key, p_signature, p_signed_at
    FROM config.feature_state f
    WHERE f.name = p_name AND f.number = p_number AND f.change_id = p_change
        AND f.emergency_off AND f.asked_by <> p_signer
    ON CONFLICT DO NOTHING;
    SELECT count(*) FROM config.switch_signature s WHERE s.name = p_name AND s.number = p_number;
$$;

CREATE FUNCTION config.guard_switch() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF TG_OP = 'INSERT' THEN
        IF NOT NEW.emergency_off THEN
            RAISE EXCEPTION 'a switch begins with a stop' USING ERRCODE = 'check_violation';
        END IF;
        RETURN NEW;
    END IF;
    IF NEW.name <> OLD.name OR NEW.number NOT IN (OLD.number, OLD.number + 1)
        OR (NEW.number > OLD.number AND NOT NEW.emergency_off)
        OR (NEW.number = OLD.number AND NEW.emergency_off AND NOT OLD.emergency_off) THEN
        RAISE EXCEPTION 'every stop takes the next number' USING ERRCODE = 'check_violation';
    END IF;
    IF NOT NEW.emergency_off AND NOT (NEW.number = OLD.number
        AND NEW.change_id IS NOT DISTINCT FROM OLD.change_id
        AND NEW.asked_by IS NOT DISTINCT FROM OLD.asked_by
        AND NEW.asked_at IS NOT DISTINCT FROM OLD.asked_at
        AND NEW.change_id IS NOT NULL
        AND (SELECT count(*) FROM config.switch_signature s
            WHERE s.name = NEW.name AND s.number = NEW.number) >= 2) THEN
        RAISE EXCEPTION 'clearing needs two signatures' USING ERRCODE = 'check_violation';
    END IF;
    RETURN NEW;
END $$;
CREATE TRIGGER c_switch BEFORE INSERT OR UPDATE ON config.feature_state
    FOR EACH ROW EXECUTE FUNCTION config.guard_switch();
ALTER TABLE config.feature_state ENABLE ALWAYS TRIGGER c_switch;

-- The first answer of each key of `config.SetFeature`.
CREATE TABLE config.switch_answer (
    intent text PRIMARY KEY CHECK (length(intent) BETWEEN 1 AND 300),
    hash text NOT NULL CHECK (hash ~ '^[0-9a-f]{64}$'),
    answer text NOT NULL CHECK (length(answer) BETWEEN 2 AND 4096),
    cause_id uuid NOT NULL
);
SELECT kit.keep('config.switch_answer', 'history');

-- The change that states that a release is active in `test`, and its signatures.
CREATE TABLE config.activation_change (
    release_id uuid PRIMARY KEY REFERENCES config.release (id),
    change_id uuid,
    cause_id uuid NOT NULL
);
CREATE INDEX activation_asked ON config.activation_change (release_id) WHERE change_id IS NOT NULL;
SELECT kit.keep('config.activation_change', 'state');

CREATE TABLE config.activation_signature (
    release_id uuid NOT NULL REFERENCES config.release (id),
    signer text NOT NULL CHECK (signer ~ '^stf_[0-9a-hjkmnp-tv-z]{26}$'),
    key_id text NOT NULL CHECK (length(key_id) BETWEEN 1 AND 64),
    signature bytea NOT NULL CHECK (length(signature) BETWEEN 1 AND 1024),
    signed_at timestamptz NOT NULL,
    cause_id uuid NOT NULL,
    PRIMARY KEY (release_id, signer)
);
SELECT kit.keep('config.activation_signature', 'history');
REVOKE INSERT ON config.activation_signature FROM config_write;

-- Only an active release of a cell named `test` is stated to be active.
CREATE FUNCTION config.attest(p_release uuid, p_change uuid, p_signer text, p_key text,
    p_signature bytea, p_signed_at timestamptz)
RETURNS bigint LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    INSERT INTO config.activation_signature (release_id, signer, key_id, signature, signed_at)
    SELECT r.id, p_signer, p_key, p_signature, p_signed_at
    FROM config.release r JOIN config.activation_change c ON c.release_id = r.id
    WHERE r.id = p_release AND c.change_id = p_change AND r.state = 'active'
        AND r.environment = 'test'
    ON CONFLICT DO NOTHING;
    SELECT count(*) FROM config.activation_signature s WHERE s.release_id = p_release;
$$;

GRANT EXECUTE ON FUNCTION config.sign_switch(text, bigint, uuid, text, text, bytea, timestamptz),
    config.attest(uuid, uuid, text, text, bytea, timestamptz) TO config_write;
