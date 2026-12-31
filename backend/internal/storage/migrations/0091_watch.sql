-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: AGPL-3.0-only

-- What an application's own watch reads, and the keys its owner stops
-- things with (SEC-145, SEC-146, ADR-0155).

-- A key whose signed orders stop an app or a plugin in one environment.
-- last_order_at is the time of the newest order carried out: an order must
-- be newer, so that none can be sent again.
CREATE TABLE stop_keys (
    id              uuid        PRIMARY KEY,
    organization_id uuid        NOT NULL REFERENCES organizations (id) ON DELETE CASCADE,
    environment_id  uuid        NOT NULL REFERENCES environments (id) ON DELETE CASCADE,
    name            text        NOT NULL,
    public_key      bytea       NOT NULL,
    created_at      timestamptz NOT NULL DEFAULT now(),
    last_order_at   timestamptz,
    CONSTRAINT stop_keys_public_key CHECK (octet_length(public_key) = 32),
    UNIQUE (environment_id, public_key)
);
SELECT plux_tenant_policy('stop_keys');

-- How often each signing key was used in a minute, added up over all
-- processes. The keys belong to the installation, so only it sees them.
CREATE TABLE signing_key_use (
    minute  timestamptz NOT NULL,
    key_id  text        NOT NULL,
    kind    text        NOT NULL,
    uses    bigint      NOT NULL CHECK (uses > 0),
    PRIMARY KEY (minute, key_id, kind)
);
ALTER TABLE signing_key_use ENABLE ROW LEVEL SECURITY;
ALTER TABLE signing_key_use FORCE ROW LEVEL SECURITY;
CREATE POLICY signing_key_use_installation ON signing_key_use
    USING (plux_in_scope('installation')) WITH CHECK (plux_in_scope('installation'));

-- The signed records made of it, each naming the hash of the one before.
CREATE TABLE signing_key_use_records (
    sequence   bigint      PRIMARY KEY CHECK (sequence > 0),
    until_time timestamptz NOT NULL,
    signed     bytea       NOT NULL,
    signature  bytea       NOT NULL,
    key_id     text        NOT NULL
);
ALTER TABLE signing_key_use_records ENABLE ROW LEVEL SECURITY;
ALTER TABLE signing_key_use_records FORCE ROW LEVEL SECURITY;
CREATE POLICY signing_key_use_records_installation ON signing_key_use_records
    USING (plux_in_scope('installation')) WITH CHECK (plux_in_scope('installation'));
