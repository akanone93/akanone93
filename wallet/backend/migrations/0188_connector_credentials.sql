-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- Credentials as the gate reports them, never a value (connectors.md §2.7, §3.7, CNX-070 to
-- CNX-073), and targets of file deliveries (§3.8, CNX-076).

CREATE TABLE connector.credential (
    cause_id uuid NOT NULL,
    connector_id text NOT NULL REFERENCES connector.registration,
    name text NOT NULL CHECK (name ~ '^[a-z0-9_-]{1,40}$'),
    format text NOT NULL CHECK (format ~ '^[a-z0-9_]{1,40}$'),
    -- A fingerprint is pairs of hex digits; a value of another form is refused.
    fingerprint text NOT NULL CHECK (fingerprint ~ '^[0-9a-f]{2}(:?[0-9a-f]{2}){0,63}$'),
    state text NOT NULL CHECK (state IN ('prepared', 'current', 'previous', 'rejected',
        'removed')),
    valid_from timestamptz,
    expires_at timestamptz,
    tested_at timestamptz,
    change_id text,
    PRIMARY KEY (connector_id, name, fingerprint)
);
CREATE UNIQUE INDEX credential_current ON connector.credential (connector_id, name)
    WHERE state = 'current';
SELECT kit.keep('connector.credential', 'state');

CREATE FUNCTION connector.guard_credential() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF OLD.state IN ('rejected', 'removed') AND NEW.state <> OLD.state THEN
        RAISE EXCEPTION 'a rejected or removed credential stays so' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard BEFORE UPDATE ON connector.credential
    FOR EACH ROW EXECUTE FUNCTION connector.guard_credential();

-- What has been told, so that each step is published once (CNX-072). Step -1: no second one.
CREATE TABLE connector.credential_told (
    cause_id uuid NOT NULL,
    connector_id text NOT NULL REFERENCES connector.registration,
    name text NOT NULL,
    fingerprint text NOT NULL,
    step integer NOT NULL,
    PRIMARY KEY (connector_id, name, fingerprint, step)
);
SELECT kit.keep('connector.credential_told', 'history');

CREATE FUNCTION connector.credential_json(p_connector text, p_name text, p_change text)
RETURNS text LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT jsonb_strip_nulls(jsonb_build_object('name', c.name, 'format', c.format,
        'fingerprint', c.fingerprint,
        'state', 'CONNECTOR_CREDENTIAL_STATE_' || upper(c.state),
        'validFrom', connector.instant(c.valid_from),
        'expiresAt', connector.instant(c.expires_at),
        'testedAt', connector.instant(c.tested_at), 'changeId', c.change_id))::text
    FROM connector.credential AS c
    WHERE c.connector_id = p_connector AND c.name = p_name
    ORDER BY c.change_id IS NOT DISTINCT FROM p_change DESC, c.state = 'current' DESC
    LIMIT 1;
$$;
GRANT EXECUTE ON FUNCTION connector.credential_json(text, text, text)
    TO connector_write, connector_read;

CREATE TABLE connector.target (
    cause_id uuid NOT NULL,
    target_ref text PRIMARY KEY CHECK (target_ref ~ '^[a-z0-9._-]{1,64}$'),
    connector_id text NOT NULL REFERENCES connector.registration,
    owner text NOT NULL,
    subject text,
    way text NOT NULL CHECK (way IN ('sftp', 'webhook')),
    host text NOT NULL CHECK (host <> '' AND host !~ '[*[:space:]/@]'),
    port integer NOT NULL CHECK (port BETWEEN 1 AND 65535),
    path text,
    sign_in_name text,
    host_key_sha256 text CHECK (host_key_sha256 ~ '^[0-9a-f]{64}$'),
    public_key text,
    evidence text NOT NULL CHECK (evidence <> ''),
    state text NOT NULL DEFAULT 'pending' CHECK (state IN ('pending', 'active', 'removed')),
    tested_at timestamptz,
    last_delivery_at timestamptz,
    -- SSH only with a registered host key (CNX-075).
    CHECK (way <> 'sftp' OR host_key_sha256 IS NOT NULL)
);
CREATE INDEX target_connector ON connector.target (connector_id);

CREATE FUNCTION connector.guard_target() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF TG_OP = 'INSERT' THEN
        IF NEW.state <> 'pending' THEN
            RAISE EXCEPTION 'a target begins pending' USING ERRCODE = 'WC003';
        END IF;
        RETURN NEW;
    END IF;
    IF OLD.state = 'removed' OR NEW.owner <> OLD.owner OR NEW.connector_id <> OLD.connector_id
    THEN
        RAISE EXCEPTION 'this change of a target is not permitted' USING ERRCODE = 'WC003';
    END IF;
    -- A changed address, path or host key has to be tested again.
    IF (NEW.host, NEW.port, NEW.path, NEW.host_key_sha256, NEW.public_key)
        IS DISTINCT FROM (OLD.host, OLD.port, OLD.path, OLD.host_key_sha256, OLD.public_key)
        AND NEW.state = 'active' THEN
        RAISE EXCEPTION 'a changed target is pending' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard BEFORE INSERT OR UPDATE ON connector.target
    FOR EACH ROW EXECUTE FUNCTION connector.guard_target();
SELECT kit.keep('connector.target', 'state');

CREATE FUNCTION connector.target_json(p_ref text) RETURNS text
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT jsonb_strip_nulls(jsonb_build_object('targetRef', t.target_ref,
        'connectorId', t.connector_id, 'owner', t.owner, 'subject', t.subject,
        'way', 'CONNECTOR_TARGET_WAY_' || upper(t.way), 'host', t.host, 'port', t.port,
        'path', t.path, 'signInName', t.sign_in_name, 'hostKeySha256', t.host_key_sha256,
        'publicKey', t.public_key, 'evidence', t.evidence,
        'state', 'CONNECTOR_TARGET_STATE_' || upper(t.state),
        'testedAt', connector.instant(t.tested_at),
        'lastDeliveryAt', connector.instant(t.last_delivery_at)))::text
    FROM connector.target AS t WHERE t.target_ref = p_ref;
$$;
GRANT EXECUTE ON FUNCTION connector.target_json(text) TO connector_write, connector_read;
