-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: AGPL-3.0-only

-- The user-data store hosted by Plux: what a phone would keep in its own
-- storage, for the people who use an app over a text channel (CHN-015,
-- CHN-016, CHN-018, ADR-0128), and the data keys it is sealed under
-- (SEC-106). Expand-only: rows and code of the previous version stay valid.
--
-- A person is a hash under a key of the app, and so is the key of a record;
-- the record itself is sealed. The database therefore knows neither who the
-- people are nor what they keep.

-- The app and the environment a transaction is bound to. Only the ussd scope
-- needs them: it serves one session, which belongs to one app.
CREATE FUNCTION plux_current_app() RETURNS uuid
    LANGUAGE sql STABLE PARALLEL SAFE
    AS $$
        SELECT nullif(current_setting('plux.app_id', true), '')::uuid
    $$;
CREATE FUNCTION plux_current_environment() RETURNS uuid
    LANGUAGE sql STABLE PARALLEL SAFE
    AS $$
        SELECT nullif(current_setting('plux.environment_id', true), '')::uuid
    $$;

CREATE TABLE user_data (
    organization_id uuid        NOT NULL REFERENCES organizations (id) ON DELETE CASCADE,
    app_id          uuid        NOT NULL REFERENCES apps (id) ON DELETE CASCADE,
    environment_id  uuid        NOT NULL REFERENCES environments (id) ON DELETE CASCADE,
    -- The person: the end-user identity of the institution, as a keyed hash.
    user_hash       bytea       NOT NULL,
    -- In clear, since it names a table of a plugin and no person.
    collection      text        NOT NULL,
    -- The record's own key as a keyed hash; the key itself is in the record.
    key_hash        bytea       NOT NULL,
    -- The data key of the app that made the hashes and sealed the record. It
    -- is no reference: the ussd role may not see that table.
    key_id          uuid        NOT NULL,
    record          bytea       NOT NULL,
    version         bigint      NOT NULL,
    -- The bytes of the key and the value, for the quota.
    size            integer     NOT NULL,
    updated_at      timestamptz NOT NULL,
    expires_at      timestamptz NOT NULL,
    PRIMARY KEY (app_id, environment_id, user_hash, collection, key_hash),
    CONSTRAINT user_data_hashes CHECK (octet_length(user_hash) = 32 AND octet_length(key_hash) = 32),
    CONSTRAINT user_data_version CHECK (version > 0),
    CONSTRAINT user_data_size CHECK (size >= 0)
);
-- Which data keys an environment still uses, and its rows when it is deleted.
CREATE INDEX user_data_environment ON user_data (environment_id, key_id);
-- What the sweep removes.
CREATE INDEX user_data_expiry ON user_data (organization_id, expires_at);
SELECT plux_tenant_policy('user_data');
SELECT plux_app_policy('user_data');
-- The ussd role answers people of many apps and could name any organisation.
-- It sees the rows of the one app and environment its transaction names, and
-- none when it names none, whether or not it also declares its scope.
CREATE POLICY plux_ussd_one_app ON user_data AS RESTRICTIVE
    USING ((NOT plux_in_scope('ussd') AND current_user <> 'plux_ussd')
           OR (app_id = plux_current_app() AND environment_id = plux_current_environment()));

-- The data keys of an app. The newest seals; a retired one still opens what
-- it sealed. The key is encrypted, and what encrypts it is wrapped by the
-- key backend, as every secret is.
CREATE TABLE user_data_keys (
    id              uuid        PRIMARY KEY,
    organization_id uuid        NOT NULL REFERENCES organizations (id) ON DELETE CASCADE,
    app_id          uuid        NOT NULL REFERENCES apps (id) ON DELETE CASCADE,
    ciphertext      bytea       NOT NULL,
    wrapped_key     bytea       NOT NULL,
    -- The key of the backend that wrapped it.
    wrapping_key_id text        NOT NULL,
    created_at      timestamptz NOT NULL DEFAULT now(),
    retired_at      timestamptz
);
CREATE UNIQUE INDEX user_data_keys_current ON user_data_keys (app_id) WHERE retired_at IS NULL;
CREATE INDEX user_data_keys_app ON user_data_keys (app_id, created_at, id);
CREATE INDEX user_data_keys_organization ON user_data_keys (organization_id);
SELECT plux_tenant_policy('user_data_keys');
SELECT plux_app_policy('user_data_keys');

-- The person who uses an app over a text channel is a data subject of its own
-- kind (SEC-162): the institution's identity for them, within one app.
ALTER TABLE dsr_requests DROP CONSTRAINT dsr_requests_kind;
ALTER TABLE dsr_requests ADD CONSTRAINT dsr_requests_kind CHECK (subject_kind IN ('device', 'user', 'end_user'));
ALTER TABLE dsr_tombstones DROP CONSTRAINT dsr_tombstones_kind;
ALTER TABLE dsr_tombstones ADD CONSTRAINT dsr_tombstones_kind CHECK (subject_kind IN ('device', 'user', 'end_user'));

-- The part of the ussd role. It changes a record in place but never moves
-- one to another person, collection or key.
CREATE FUNCTION plux_ussd_grants_user_data() RETURNS void
    LANGUAGE sql
    AS $$
        GRANT SELECT, INSERT, DELETE ON user_data TO plux_ussd;
        GRANT UPDATE (record, version, size, updated_at, expires_at) ON user_data TO plux_ussd;
        GRANT EXECUTE ON FUNCTION plux_current_app(), plux_current_environment() TO plux_ussd;
    $$;
SELECT plux_ussd_grants();
