-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: AGPL-3.0-only

-- How an app sends SMS and the messages that wait or were sent (CHN-027,
-- USSD-030, ADR-0130). Expand-only: rows and code of the previous version
-- stay valid.

-- How an app sends in one environment. Without a row, or without a
-- connection, it sends nothing.
CREATE TABLE sms_settings (
    app_id             uuid        NOT NULL REFERENCES apps (id) ON DELETE CASCADE,
    environment_id     uuid        NOT NULL REFERENCES environments (id) ON DELETE CASCADE,
    organization_id    uuid        NOT NULL REFERENCES organizations (id) ON DELETE CASCADE,
    adapter_id         uuid,
    sender             text        NOT NULL DEFAULT '',
    -- The switched-off templates, each as "plugin/template".
    disabled_templates text[]      NOT NULL DEFAULT '{}',
    version            bigint      NOT NULL DEFAULT 1,
    updated_at         timestamptz NOT NULL,
    updated_by         text        NOT NULL,
    PRIMARY KEY (app_id, environment_id),
    -- A connection an app sends through cannot be removed. The check waits
    -- for the end of the statement, so that deleting an organisation still
    -- removes both.
    CONSTRAINT sms_settings_adapter FOREIGN KEY (organization_id, adapter_id) REFERENCES ussd_adapters (organization_id, id)
);
CREATE INDEX sms_settings_adapter_id ON sms_settings (organization_id, adapter_id);
SELECT plux_tenant_policy('sms_settings');
SELECT plux_app_policy('sms_settings');
CREATE POLICY plux_ussd_read ON sms_settings FOR SELECT USING (plux_in_scope('ussd'));

-- The outbox and the record of every message. The number and the text are in
-- sealed and nowhere else, and only while the message waits.
CREATE TABLE sms_messages (
    id              uuid        PRIMARY KEY,
    organization_id uuid        NOT NULL REFERENCES organizations (id) ON DELETE CASCADE,
    app_id          uuid        NOT NULL REFERENCES apps (id) ON DELETE CASCADE,
    environment_id  uuid        NOT NULL REFERENCES environments (id) ON DELETE CASCADE,
    plugin          text        NOT NULL,
    -- Empty for a link or a text the app itself hands over (CHN-008).
    template        text        NOT NULL,
    channel         text        NOT NULL,
    -- The connection that sends it, kept as what was used: it is no
    -- reference, so an old message does not hold a connection.
    adapter_id      uuid        NOT NULL,
    state           text        NOT NULL DEFAULT 'queued',
    -- The operator's code of a failure, or one of Plux's own words.
    reason          text        NOT NULL DEFAULT '',
    segments        integer     NOT NULL,
    -- The recipient as a keyed hash (USSD-038), for the daily limit and for
    -- repeats.
    number_hash     bytea       NOT NULL,
    sealed          bytea,
    -- The text-channel key it is sealed under. It is kept as what was used.
    key_id          uuid        NOT NULL,
    -- The operator's ID of the message, which a delivery report names.
    provider_id     text        NOT NULL DEFAULT '',
    attempts        integer     NOT NULL DEFAULT 0,
    -- When a queued message is due, or when the lease of one that is being
    -- sent ends.
    next_attempt_at timestamptz NOT NULL,
    expires_at      timestamptz NOT NULL,
    idempotency_key text        NOT NULL,
    created_at      timestamptz NOT NULL,
    updated_at      timestamptz NOT NULL,
    CONSTRAINT sms_messages_once UNIQUE (app_id, number_hash, idempotency_key),
    CONSTRAINT sms_messages_state CHECK (state IN ('queued', 'sending', 'sent', 'delivered', 'failed', 'expired')),
    -- The body is gone with the statement that ends the wait (USSD-030).
    CONSTRAINT sms_messages_body CHECK ((sealed IS NOT NULL) = (state IN ('queued', 'sending'))),
    -- A code and never a text or a number.
    CONSTRAINT sms_messages_reason CHECK (reason ~ '^[A-Za-z0-9_.:-]{0,64}$' AND reason !~ '[0-9]{7}'),
    CONSTRAINT sms_messages_number CHECK (octet_length(number_hash) = 32)
);
CREATE INDEX sms_messages_due ON sms_messages (next_attempt_at, id) WHERE state IN ('queued', 'sending');
CREATE INDEX sms_messages_expiry ON sms_messages (expires_at) WHERE state IN ('queued', 'sending');
CREATE INDEX sms_messages_provider ON sms_messages (adapter_id, provider_id) WHERE provider_id <> '';
CREATE INDEX sms_messages_list ON sms_messages (app_id, environment_id, id);
CREATE INDEX sms_messages_number_day ON sms_messages (app_id, number_hash, created_at);
CREATE INDEX sms_messages_retention ON sms_messages (organization_id, app_id, created_at);
SELECT plux_tenant_policy('sms_messages');
SELECT plux_app_policy('sms_messages');
-- The ussd role sends the messages of every organisation, because it holds
-- the connections to the operators.
CREATE POLICY plux_ussd_send ON sms_messages USING (plux_in_scope('ussd')) WITH CHECK (plux_in_scope('ussd'));

-- This migration's part of the rights of the database role plux_ussd
-- (DEP-063). It queues what a session sends and moves a message along; it
-- changes neither whose message it is nor what it was made from, and deletes
-- none.
CREATE FUNCTION plux_ussd_grants_sms() RETURNS void
    LANGUAGE sql
    AS $$
        GRANT SELECT ON sms_settings TO plux_ussd;
        GRANT SELECT, INSERT ON sms_messages TO plux_ussd;
        GRANT UPDATE (state, reason, sealed, provider_id, attempts, next_attempt_at, updated_at) ON sms_messages TO plux_ussd;
    $$;
SELECT plux_ussd_grants();
