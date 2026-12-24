-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: AGPL-3.0-only

-- Telemetry and metering of text channels (CHN-022, CHN-030, USSD-038).

-- A text session has no device, and an event of analytics_events must have
-- one, so the events of text channels have a table of their own. Rollups and
-- funnels read both. user_hash is the person's keyed number hash and is empty
-- where nothing personal may be recorded (SEC-161).
CREATE TABLE analytics_text_events (
    id               uuid        NOT NULL,
    organization_id  uuid        NOT NULL REFERENCES organizations (id) ON DELETE CASCADE,
    app_id           uuid        NOT NULL REFERENCES apps (id) ON DELETE CASCADE,
    environment_id   uuid        NOT NULL REFERENCES environments (id) ON DELETE CASCADE,
    channel          text        NOT NULL,
    user_hash        text        NOT NULL DEFAULT '',
    name             text        NOT NULL,
    time             timestamptz NOT NULL,
    release_sequence bigint      NOT NULL DEFAULT 0,
    plugin_key       text        NOT NULL DEFAULT '',
    route            text        NOT NULL DEFAULT '',
    fields           jsonb       NOT NULL DEFAULT '{}',
    received_at      timestamptz NOT NULL DEFAULT now(),
    locale           text        NOT NULL DEFAULT '',
    category         text        NOT NULL DEFAULT 'necessary',
    PRIMARY KEY (id, time),
    CONSTRAINT analytics_text_events_category CHECK (category IN ('necessary', 'analytics', 'experiments'))
);
CREATE INDEX analytics_text_events_app ON analytics_text_events (app_id, environment_id, time);
CREATE INDEX analytics_text_events_time ON analytics_text_events (organization_id, time);
CREATE INDEX analytics_text_events_received ON analytics_text_events (organization_id, received_at);
SELECT plux_tenant_policy('analytics_text_events');
SELECT plux_app_policy('analytics_text_events');

-- The events of devices and of text channels as one, for the queries that
-- count both. It reads with the rights and the row-level security of whoever
-- asks. A device's channel is empty.
CREATE VIEW analytics_all_events WITH (security_invoker = true) AS
SELECT id, organization_id, app_id, environment_id, name, time, received_at, release_sequence, plugin_key, route, fields,
       device_class, locale, ''::text AS channel, device_id::text AS subject
  FROM analytics_events
 UNION ALL
SELECT id, organization_id, app_id, environment_id, name, time, received_at, release_sequence, plugin_key, route, fields,
       ''::text AS device_class, locale, channel, user_hash AS subject
  FROM analytics_text_events;

ALTER TABLE analytics_rollups ADD COLUMN channel text NOT NULL DEFAULT '';
ALTER TABLE analytics_rollups DROP CONSTRAINT analytics_rollups_pkey;
ALTER TABLE analytics_rollups ADD PRIMARY KEY
    (app_id, environment_id, granularity, event_name, bucket, release_sequence, plugin_key, page, device_class, locale, channel);

-- What is metered, one row per app, environment, channel and day (UTC).
CREATE TABLE ussd_usage (
    organization_id uuid   NOT NULL REFERENCES organizations (id) ON DELETE CASCADE,
    app_id          uuid   NOT NULL REFERENCES apps (id) ON DELETE CASCADE,
    environment_id  uuid   NOT NULL REFERENCES environments (id) ON DELETE CASCADE,
    channel         text   NOT NULL,
    day             date   NOT NULL,
    sessions        bigint NOT NULL DEFAULT 0,
    screens         bigint NOT NULL DEFAULT 0,
    pushes          bigint NOT NULL DEFAULT 0,
    sms_segments    bigint NOT NULL DEFAULT 0,
    PRIMARY KEY (app_id, environment_id, channel, day)
);
CREATE INDEX ussd_usage_org ON ussd_usage (organization_id, day);
SELECT plux_tenant_policy('ussd_usage');
SELECT plux_app_policy('ussd_usage');

-- The batches of counts already added, so that a batch sent again after a
-- lost answer is not counted twice.
CREATE TABLE ussd_usage_batches (
    organization_id uuid        NOT NULL REFERENCES organizations (id) ON DELETE CASCADE,
    id              uuid        NOT NULL,
    at              timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (organization_id, id)
);
SELECT plux_tenant_policy('ussd_usage_batches');

-- The numbers whose sessions the dev tools may follow, by their keyed hash.
CREATE TABLE ussd_test_numbers (
    id              uuid        PRIMARY KEY,
    organization_id uuid        NOT NULL REFERENCES organizations (id) ON DELETE CASCADE,
    app_id          uuid        NOT NULL REFERENCES apps (id) ON DELETE CASCADE,
    environment_id  uuid        NOT NULL REFERENCES environments (id) ON DELETE CASCADE,
    number_hash     text        NOT NULL,
    label           text        NOT NULL DEFAULT '',
    expires_at      timestamptz NOT NULL,
    created_by      text        NOT NULL,
    created_at      timestamptz NOT NULL DEFAULT now(),
    UNIQUE (app_id, environment_id, number_hash)
);
SELECT plux_tenant_policy('ussd_test_numbers');
SELECT plux_app_policy('ussd_test_numbers');

-- The dev events of those sessions, kept for an hour.
CREATE TABLE ussd_debug_events (
    sequence        bigint      GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    organization_id uuid        NOT NULL REFERENCES organizations (id) ON DELETE CASCADE,
    app_id          uuid        NOT NULL REFERENCES apps (id) ON DELETE CASCADE,
    environment_id  uuid        NOT NULL REFERENCES environments (id) ON DELETE CASCADE,
    at              timestamptz NOT NULL,
    event           bytea       NOT NULL
);
CREATE INDEX ussd_debug_events_read ON ussd_debug_events (app_id, environment_id, sequence);
CREATE INDEX ussd_debug_events_age ON ussd_debug_events (organization_id, at);
SELECT plux_tenant_policy('ussd_debug_events');
SELECT plux_app_policy('ussd_debug_events');

-- The part of the ussd role: it records, and reads only what it needs to.

CREATE FUNCTION plux_ussd_grants_telemetry() RETURNS void
    LANGUAGE sql
    AS $$
        GRANT INSERT ON analytics_text_events TO plux_ussd;
        GRANT SELECT (id, time, organization_id, app_id) ON analytics_text_events TO plux_ussd;
        GRANT SELECT, INSERT, UPDATE ON ussd_usage TO plux_ussd;
        GRANT SELECT, INSERT, DELETE ON ussd_usage_batches TO plux_ussd;
        GRANT SELECT (organization_id, app_id, environment_id, number_hash, expires_at) ON ussd_test_numbers TO plux_ussd;
        GRANT INSERT, DELETE ON ussd_debug_events TO plux_ussd;
        GRANT SELECT (sequence, organization_id, at) ON ussd_debug_events TO plux_ussd;
    $$;
SELECT plux_ussd_grants();
