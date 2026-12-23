-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: AGPL-3.0-only

-- The institution's side of an app on a text channel: the delegate that
-- verifies PINs, the one that keeps user data, and the institution's public
-- keys (USSD-020, USSD-037, STU-147, ADR-0126, ADR-0128). Expand-only: rows
-- and code of the previous version stay valid.

CREATE TABLE ussd_delegates (
    id                 uuid        PRIMARY KEY,
    organization_id    uuid        NOT NULL REFERENCES organizations (id) ON DELETE CASCADE,
    app_id             uuid        NOT NULL REFERENCES apps (id) ON DELETE CASCADE,
    environment_id     uuid        NOT NULL REFERENCES environments (id) ON DELETE CASCADE,
    purpose            text        NOT NULL,
    transport          text        NOT NULL,
    -- Where an https delegate listens, or the name of the Plux Function.
    endpoint           text        NOT NULL DEFAULT '',
    function_name      text        NOT NULL DEFAULT '',
    -- What the endpoint's certificate must chain to, as PEM; '' for the
    -- public roots. Certificates are no secret; the key of ours is one.
    server_roots       text        NOT NULL DEFAULT '',
    client_certificate text        NOT NULL DEFAULT '',
    -- The country the endpoint is declared to stand in; empty when nobody
    -- has said (USSD-037).
    region             text        NOT NULL DEFAULT '',
    enabled            boolean     NOT NULL DEFAULT false,
    version            bigint      NOT NULL DEFAULT 1,
    created_at         timestamptz NOT NULL DEFAULT now(),
    updated_at         timestamptz NOT NULL DEFAULT now(),
    created_by         text        NOT NULL,
    updated_by         text        NOT NULL,
    CONSTRAINT ussd_delegates_purpose CHECK (purpose IN ('auth', 'storage')),
    CONSTRAINT ussd_delegates_transport CHECK (transport IN ('https', 'function')),
    CONSTRAINT ussd_delegates_target CHECK (
        (transport = 'https') = (endpoint <> '') AND (transport = 'function') = (function_name <> '')),
    CONSTRAINT ussd_delegates_region_form CHECK (region ~ '^([A-Z]{2})?$'),
    CONSTRAINT ussd_delegates_one UNIQUE (app_id, environment_id, purpose),
    -- What the tables below refer to, so that none of their rows can join a
    -- delegate to another organisation.
    CONSTRAINT ussd_delegates_owner UNIQUE (organization_id, id)
);
CREATE INDEX ussd_delegates_environment ON ussd_delegates (environment_id);
SELECT plux_tenant_policy('ussd_delegates');
SELECT plux_app_policy('ussd_delegates');
CREATE POLICY plux_ussd_read ON ussd_delegates FOR SELECT USING (plux_in_scope('ussd'));

-- The secret fields of a delegate, each sealed on its own (SEC-106). The
-- 'ussd' scope has no policy here on purpose: a runtime gets opened secrets
-- from the api role and never the sealed ones from the database.
CREATE TABLE ussd_delegate_secrets (
    delegate_id     uuid  NOT NULL,
    organization_id uuid  NOT NULL REFERENCES organizations (id) ON DELETE CASCADE,
    name            text  NOT NULL,
    ciphertext      bytea NOT NULL,
    wrapped_key     bytea NOT NULL,
    key_id          text  NOT NULL,
    PRIMARY KEY (delegate_id, name),
    FOREIGN KEY (organization_id, delegate_id) REFERENCES ussd_delegates (organization_id, id) ON DELETE CASCADE
);
CREATE INDEX ussd_delegate_secrets_owner ON ussd_delegate_secrets (organization_id, delegate_id);
SELECT plux_tenant_policy('ussd_delegate_secrets');

-- The institution's public keys: the ones PINs are sealed to and the ones
-- its approvals are verified with. A rotation adds a key and retires the one
-- before it, so both are valid for a while.
CREATE TABLE institution_keys (
    id              uuid        PRIMARY KEY,
    organization_id uuid        NOT NULL REFERENCES organizations (id) ON DELETE CASCADE,
    delegate_id     uuid        NOT NULL,
    key_use         text        NOT NULL,
    -- The institution's own name for the key.
    key_id          text        NOT NULL,
    -- An uncompressed point of P-256.
    public_key      bytea       NOT NULL,
    not_before      timestamptz NOT NULL,
    retired_at      timestamptz,
    created_at      timestamptz NOT NULL DEFAULT now(),
    created_by      text        NOT NULL,
    FOREIGN KEY (organization_id, delegate_id) REFERENCES ussd_delegates (organization_id, id) ON DELETE CASCADE,
    CONSTRAINT institution_keys_use CHECK (key_use IN ('pin', 'approval')),
    CONSTRAINT institution_keys_point CHECK (octet_length(public_key) = 65),
    CONSTRAINT institution_keys_name UNIQUE (delegate_id, key_use, key_id)
);
CREATE INDEX institution_keys_owner ON institution_keys (organization_id, delegate_id);
SELECT plux_tenant_policy('institution_keys');
CREATE POLICY plux_ussd_read ON institution_keys FOR SELECT USING (plux_in_scope('ussd'));

-- This migration's part of the rights of the database role plux_ussd
-- (DEP-063). It reads what a session needs, not who configured it, and
-- ussd_delegate_secrets not at all.
CREATE FUNCTION plux_ussd_grants_identity() RETURNS void
    LANGUAGE sql
    AS $$
        GRANT SELECT (id, organization_id, app_id, environment_id, purpose, transport, endpoint, function_name,
                      server_roots, client_certificate, region, enabled, version) ON ussd_delegates TO plux_ussd;
        GRANT SELECT (id, organization_id, delegate_id, key_use, key_id, public_key, not_before, retired_at)
            ON institution_keys TO plux_ussd;
    $$;
SELECT plux_ussd_grants();
