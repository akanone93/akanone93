-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: AGPL-3.0-only

-- The approval of a USSD action in the registered app (USSD-028, ADR-0126):
-- which apps ask for one, who is signed in on a device, and the action that
-- waits for a person. Expand-only: rows and code of the previous version stay
-- valid. The database role plux_ussd gets no right here: a session asks the
-- api role, which decides.

-- The apps that asked for an approval and when they last did. Without a row
-- nothing is kept about the devices of an app.
CREATE TABLE inapp_approval_apps (
    app_id          uuid        NOT NULL REFERENCES apps (id) ON DELETE CASCADE,
    environment_id  uuid        NOT NULL REFERENCES environments (id) ON DELETE CASCADE,
    organization_id uuid        NOT NULL REFERENCES organizations (id) ON DELETE CASCADE,
    asked_at        timestamptz NOT NULL,
    PRIMARY KEY (app_id, environment_id)
);
CREATE INDEX inapp_approval_apps_environment ON inapp_approval_apps (environment_id);
SELECT plux_tenant_policy('inapp_approval_apps');
SELECT plux_app_policy('inapp_approval_apps');

-- Who is signed in on a device, as an exchange of their token proved it
-- (SEC-026). The person is a keyed hash and never an identifier.
CREATE TABLE device_end_users (
    device_id       uuid        PRIMARY KEY REFERENCES devices (id) ON DELETE CASCADE,
    organization_id uuid        NOT NULL REFERENCES organizations (id) ON DELETE CASCADE,
    app_id          uuid        NOT NULL REFERENCES apps (id) ON DELETE CASCADE,
    environment_id  uuid        NOT NULL REFERENCES environments (id) ON DELETE CASCADE,
    person_hash     bytea       NOT NULL,
    -- When the token that proved it ended. After it the row only says which
    -- devices to notify.
    proven_until    timestamptz NOT NULL,
    CONSTRAINT device_end_users_person CHECK (octet_length(person_hash) = 32)
);
CREATE INDEX device_end_users_person ON device_end_users (app_id, person_hash);
CREATE INDEX device_end_users_environment ON device_end_users (environment_id);
CREATE INDEX device_end_users_retention ON device_end_users (app_id, proven_until);
SELECT plux_tenant_policy('device_end_users');
SELECT plux_app_policy('device_end_users');

-- The action that waits for a person, one in each app and environment: the
-- key is the person, so that a new one replaces it.
CREATE TABLE inapp_approvals (
    id              uuid        NOT NULL,
    organization_id uuid        NOT NULL REFERENCES organizations (id) ON DELETE CASCADE,
    app_id          uuid        NOT NULL REFERENCES apps (id) ON DELETE CASCADE,
    environment_id  uuid        NOT NULL REFERENCES environments (id) ON DELETE CASCADE,
    person_hash     bytea       NOT NULL,
    -- A keyed hash of the operation and the canonical summary: an approval is
    -- good for exactly this action.
    action_hash     bytea       NOT NULL,
    data_source     text        NOT NULL,
    operation       text        NOT NULL,
    -- The summary, sealed under the installation's key and bound to this row.
    sealed          bytea       NOT NULL,
    challenge       bytea       NOT NULL,
    state           text        NOT NULL DEFAULT 'open',
    -- The device that answered.
    device_id       uuid        REFERENCES devices (id) ON DELETE CASCADE,
    -- When the devices of the person were last notified. A request keeps it
    -- from the one it replaces.
    notified_at     timestamptz,
    created_at      timestamptz NOT NULL,
    expires_at      timestamptz NOT NULL,
    PRIMARY KEY (app_id, environment_id, person_hash),
    CONSTRAINT inapp_approvals_id UNIQUE (id),
    CONSTRAINT inapp_approvals_person CHECK (octet_length(person_hash) = 32),
    CONSTRAINT inapp_approvals_action CHECK (octet_length(action_hash) = 32),
    CONSTRAINT inapp_approvals_challenge CHECK (octet_length(challenge) = 32),
    CONSTRAINT inapp_approvals_state CHECK (state IN ('open', 'approved', 'declined')),
    CONSTRAINT inapp_approvals_answered CHECK ((state = 'open') = (device_id IS NULL)),
    CONSTRAINT inapp_approvals_life CHECK (expires_at > created_at)
);
CREATE INDEX inapp_approvals_environment ON inapp_approvals (environment_id);
CREATE INDEX inapp_approvals_device ON inapp_approvals (device_id);
CREATE INDEX inapp_approvals_expiry ON inapp_approvals (organization_id, expires_at);
SELECT plux_tenant_policy('inapp_approvals');
SELECT plux_app_policy('inapp_approvals');
