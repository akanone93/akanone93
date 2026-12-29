-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: AGPL-3.0-only

-- The server runtimes an installation administrator has enrolled, their
-- public keys and the apps they may serve, and the keys text channels seal
-- their data under (USSD-031 to USSD-033, ADR-0125). Expand-only: rows and
-- code of the previous version stay valid.
--
-- A runtime belongs to the installation, so its tables are seen only by a
-- transaction that declared the installation scope. The database role
-- plux_ussd gets no right on any table here: a runtime learns what it may do
-- from the api role alone.

-- An enrolled runtime. Revocation is final: the row stays, so that its name
-- and its keys are never taken again.
CREATE TABLE server_runtimes (
    id                uuid        PRIMARY KEY,
    name              text        NOT NULL UNIQUE,
    status            text        NOT NULL DEFAULT 'active',
    -- A URI or DNS name every certificate of the runtime carries; '' when
    -- the fingerprint of its certificate identifies it.
    workload_identity text        NOT NULL DEFAULT '',
    created_by        text        NOT NULL,
    created_at        timestamptz NOT NULL DEFAULT now(),
    revoked_by        text        NOT NULL DEFAULT '',
    revoked_reason    text        NOT NULL DEFAULT '',
    revoked_at        timestamptz,
    last_seen_at      timestamptz,
    CONSTRAINT server_runtimes_name_form CHECK (name ~ '^[a-z0-9]([a-z0-9-]{0,62}[a-z0-9])?$'),
    CONSTRAINT server_runtimes_status CHECK (status IN ('active', 'revoked')),
    CONSTRAINT server_runtimes_revoked CHECK ((status = 'revoked') = (revoked_at IS NOT NULL))
);
ALTER TABLE server_runtimes ENABLE ROW LEVEL SECURITY;
ALTER TABLE server_runtimes FORCE ROW LEVEL SECURITY;
CREATE POLICY plux_installation ON server_runtimes USING (plux_in_scope('installation'));

-- The key generations of a runtime. Rotation adds one, and the ones before
-- it stop working at retired_at, which lies ahead until the new one is used.
-- A proof key is enrolled once, for one runtime.
CREATE TABLE server_runtime_keys (
    runtime_id         uuid        NOT NULL REFERENCES server_runtimes (id) ON DELETE CASCADE,
    generation         integer     NOT NULL,
    proof_thumbprint   text        NOT NULL UNIQUE,
    -- Public keys, as uncompressed points of P-256.
    proof_key          bytea       NOT NULL,
    agreement_key      bytea       NOT NULL,
    certificate_sha256 bytea       NOT NULL,
    backend            text        NOT NULL,
    created_at         timestamptz NOT NULL DEFAULT now(),
    first_used_at      timestamptz,
    retired_at         timestamptz,
    PRIMARY KEY (runtime_id, generation),
    CONSTRAINT server_runtime_keys_points CHECK (octet_length(proof_key) = 65 AND octet_length(agreement_key) = 65),
    CONSTRAINT server_runtime_keys_certificate CHECK (octet_length(certificate_sha256) = 32),
    CONSTRAINT server_runtime_keys_backend CHECK (backend IN ('file', 'vault', 'pkcs11'))
);
ALTER TABLE server_runtime_keys ENABLE ROW LEVEL SECURITY;
ALTER TABLE server_runtime_keys FORCE ROW LEVEL SECURITY;
CREATE POLICY plux_installation ON server_runtime_keys USING (plux_in_scope('installation'));

-- What a runtime may serve: an app, or with no app every app of the
-- organisation. Deleting an app deletes the row; setting the column to NULL
-- instead would widen the scope to the organisation.
CREATE TABLE server_runtime_scopes (
    runtime_id      uuid NOT NULL REFERENCES server_runtimes (id) ON DELETE CASCADE,
    organization_id uuid NOT NULL REFERENCES organizations (id) ON DELETE CASCADE,
    app_id          uuid REFERENCES apps (id) ON DELETE CASCADE,
    UNIQUE NULLS NOT DISTINCT (runtime_id, organization_id, app_id)
);
CREATE INDEX server_runtime_scopes_organization ON server_runtime_scopes (organization_id);
CREATE INDEX server_runtime_scopes_app ON server_runtime_scopes (app_id);
ALTER TABLE server_runtime_scopes ENABLE ROW LEVEL SECURITY;
ALTER TABLE server_runtime_scopes FORCE ROW LEVEL SECURITY;
CREATE POLICY plux_tenant ON server_runtime_scopes USING (plux_in_scope('installation'));
SELECT plux_app_policy('server_runtime_scopes');

-- The keys an app's text channels derive their keys from, sealed under the
-- installation's key. The newest is the current one; the older ones still
-- open what was sealed before a rotation.
CREATE TABLE text_channel_keys (
    id              uuid        PRIMARY KEY,
    organization_id uuid        NOT NULL REFERENCES organizations (id) ON DELETE CASCADE,
    app_id          uuid        NOT NULL REFERENCES apps (id) ON DELETE CASCADE,
    sealed          bytea       NOT NULL,
    created_at      timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX text_channel_keys_app ON text_channel_keys (app_id, created_at DESC);
CREATE INDEX text_channel_keys_organization ON text_channel_keys (organization_id);
SELECT plux_tenant_policy('text_channel_keys');
SELECT plux_app_policy('text_channel_keys');

-- When the audit log last recorded that a runtime was given a key, so that
-- every replica together writes one entry a day and not one per call.
CREATE TABLE text_channel_key_deliveries (
    key_id          uuid        NOT NULL REFERENCES text_channel_keys (id) ON DELETE CASCADE,
    runtime_id      uuid        NOT NULL REFERENCES server_runtimes (id) ON DELETE CASCADE,
    organization_id uuid        NOT NULL REFERENCES organizations (id) ON DELETE CASCADE,
    audited_at      timestamptz NOT NULL,
    PRIMARY KEY (key_id, runtime_id)
);
CREATE INDEX text_channel_key_deliveries_runtime ON text_channel_key_deliveries (runtime_id);
CREATE INDEX text_channel_key_deliveries_organization ON text_channel_key_deliveries (organization_id);
SELECT plux_tenant_policy('text_channel_key_deliveries');
