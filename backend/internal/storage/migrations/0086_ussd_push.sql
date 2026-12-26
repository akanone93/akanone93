-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: AGPL-3.0-only

-- USSD push: which uses an app has switched on, the pushes that wait or were
-- sent, and when a person last did something (USSD-029, ADR-0130).
-- Expand-only: rows and code of the previous version stay valid.

-- What an app may push in one environment. Without a row it pushes nothing.
CREATE TABLE ussd_push_settings (
    app_id          uuid        NOT NULL REFERENCES apps (id) ON DELETE CASCADE,
    environment_id  uuid        NOT NULL REFERENCES environments (id) ON DELETE CASCADE,
    organization_id uuid        NOT NULL REFERENCES organizations (id) ON DELETE CASCADE,
    confirmation    boolean     NOT NULL DEFAULT false,
    server_prompt   boolean     NOT NULL DEFAULT false,
    pin_in_push     boolean     NOT NULL DEFAULT false,
    -- What every pushed screen begins with.
    registered_name text        NOT NULL,
    -- The quiet hours in minutes of the day in time_zone; an end before the
    -- start is on the next day.
    quiet_start     integer     NOT NULL,
    quiet_end       integer     NOT NULL,
    time_zone       text        NOT NULL,
    version         bigint      NOT NULL DEFAULT 1,
    updated_at      timestamptz NOT NULL,
    updated_by      text        NOT NULL,
    PRIMARY KEY (app_id, environment_id),
    CONSTRAINT ussd_push_settings_name CHECK (registered_name <> '' AND registered_name !~ '[[:cntrl:]]'),
    CONSTRAINT ussd_push_settings_quiet CHECK (
        quiet_start BETWEEN 0 AND 1439 AND quiet_end BETWEEN 0 AND 1439 AND quiet_start <> quiet_end)
);
CREATE INDEX ussd_push_settings_environment ON ussd_push_settings (environment_id);
SELECT plux_tenant_policy('ussd_push_settings');
SELECT plux_app_policy('ussd_push_settings');
CREATE POLICY plux_ussd_read ON ussd_push_settings FOR SELECT USING (plux_in_scope('ussd'));

-- When a person last did something in an app, by the keyed hash of the number
-- (USSD-038). A PIN is asked in a push only shortly after that.
CREATE TABLE ussd_push_actions (
    app_id          uuid        NOT NULL REFERENCES apps (id) ON DELETE CASCADE,
    environment_id  uuid        NOT NULL REFERENCES environments (id) ON DELETE CASCADE,
    organization_id uuid        NOT NULL REFERENCES organizations (id) ON DELETE CASCADE,
    number_hash     bytea       NOT NULL,
    acted_at        timestamptz NOT NULL,
    PRIMARY KEY (app_id, environment_id, number_hash),
    CONSTRAINT ussd_push_actions_number CHECK (octet_length(number_hash) = 32)
);
CREATE INDEX ussd_push_actions_environment ON ussd_push_actions (environment_id);
CREATE INDEX ussd_push_actions_retention ON ussd_push_actions (organization_id, acted_at);
SELECT plux_tenant_policy('ussd_push_actions');
SELECT plux_app_policy('ussd_push_actions');

-- The outbox and the record of every push. The number and the parameters are
-- in sealed and nowhere else, and only while the push waits.
CREATE TABLE ussd_pushes (
    id              uuid        PRIMARY KEY,
    organization_id uuid        NOT NULL REFERENCES organizations (id) ON DELETE CASCADE,
    app_id          uuid        NOT NULL REFERENCES apps (id) ON DELETE CASCADE,
    environment_id  uuid        NOT NULL REFERENCES environments (id) ON DELETE CASCADE,
    push_use        text        NOT NULL,
    plugin          text        NOT NULL,
    page            text        NOT NULL,
    -- Until when the session of the push may ask for the PIN; null for one
    -- that may not.
    pin_until       timestamptz,
    -- The connection that sends it and the code it comes from, kept as what
    -- was used: they are no references, so an old push holds nothing.
    adapter_id      uuid        NOT NULL,
    short_code      text        NOT NULL,
    state           text        NOT NULL DEFAULT 'queued',
    -- A code of Plux or one of its own words.
    reason          text        NOT NULL DEFAULT '',
    number_hash     bytea       NOT NULL,
    sealed          bytea,
    -- The text-channel key it is sealed under. It is kept as what was used.
    key_id          uuid        NOT NULL,
    attempts        integer     NOT NULL DEFAULT 0,
    -- When a queued push is due, or when the lease of one that is being sent
    -- ends.
    next_attempt_at timestamptz NOT NULL,
    expires_at      timestamptz NOT NULL,
    idempotency_key text        NOT NULL,
    created_at      timestamptz NOT NULL,
    updated_at      timestamptz NOT NULL,
    CONSTRAINT ussd_pushes_once UNIQUE (app_id, environment_id, number_hash, idempotency_key),
    CONSTRAINT ussd_pushes_use CHECK (push_use IN ('confirmation', 'serverPrompt')),
    CONSTRAINT ussd_pushes_state CHECK (state IN ('queued', 'sending', 'sent', 'failed', 'expired')),
    -- The number is gone with the statement that ends the wait.
    CONSTRAINT ussd_pushes_body CHECK ((sealed IS NOT NULL) = (state IN ('queued', 'sending'))),
    -- Nobody waits with a PIN beyond its window.
    CONSTRAINT ussd_pushes_pin CHECK (pin_until IS NULL OR expires_at <= pin_until),
    -- A code and never a text or a number.
    CONSTRAINT ussd_pushes_reason CHECK (reason ~ '^[A-Za-z0-9_.:-]{0,64}$' AND reason !~ '[0-9]{7}'),
    CONSTRAINT ussd_pushes_number CHECK (octet_length(number_hash) = 32)
);
CREATE INDEX ussd_pushes_due ON ussd_pushes (next_attempt_at, id) WHERE state IN ('queued', 'sending');
CREATE INDEX ussd_pushes_list ON ussd_pushes (app_id, environment_id, id);
CREATE INDEX ussd_pushes_environment ON ussd_pushes (environment_id);
CREATE INDEX ussd_pushes_number_day ON ussd_pushes (app_id, number_hash, created_at);
CREATE INDEX ussd_pushes_retention ON ussd_pushes (organization_id, app_id, created_at);
SELECT plux_tenant_policy('ussd_pushes');
SELECT plux_app_policy('ussd_pushes');
-- The ussd role sends the pushes of every organisation, because it holds the
-- connections to the operators.
CREATE POLICY plux_ussd_send ON ussd_pushes USING (plux_in_scope('ussd')) WITH CHECK (plux_in_scope('ussd'));

-- This migration's part of the rights of the database role plux_ussd
-- (DEP-063). It queues what a session asks for and moves a push along; it
-- can neither switch a use on, nor change whom a push is for or what it
-- opens, nor delete one.
CREATE FUNCTION plux_ussd_grants_push() RETURNS void
    LANGUAGE sql
    AS $$
        GRANT SELECT ON ussd_push_settings TO plux_ussd;
        GRANT SELECT, INSERT ON ussd_push_actions TO plux_ussd;
        GRANT UPDATE (acted_at) ON ussd_push_actions TO plux_ussd;
        GRANT SELECT, INSERT ON ussd_pushes TO plux_ussd;
        GRANT UPDATE (state, reason, sealed, attempts, next_attempt_at, updated_at) ON ussd_pushes TO plux_ussd;
    $$;
SELECT plux_ussd_grants();
