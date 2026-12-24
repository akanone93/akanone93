-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: AGPL-3.0-only

-- What a person chose on a text channel: their language and their answer
-- about the use of their data (USSD-018, CHN-021). Expand-only: rows and code
-- of the previous version stay valid.

CREATE TABLE text_channel_profiles (
    organization_id uuid        NOT NULL REFERENCES organizations (id) ON DELETE CASCADE,
    app_id          uuid        NOT NULL REFERENCES apps (id) ON DELETE CASCADE,
    environment_id  uuid        NOT NULL REFERENCES environments (id) ON DELETE CASCADE,
    channel         text        NOT NULL,
    -- The number of the person as a keyed hash of the app (USSD-038). It says
    -- nothing about the number without the key.
    person_hash     text        NOT NULL,
    -- The identity the institution gave the person, as user_data has it, or
    -- null for somebody it does not know. A data-subject request names it.
    user_hash       bytea,
    -- Empty until the person has chosen.
    locale          text        NOT NULL,
    consent         text        NOT NULL,
    updated_at      timestamptz NOT NULL,
    PRIMARY KEY (app_id, environment_id, channel, person_hash),
    CONSTRAINT text_channel_profiles_person CHECK (person_hash ~ '^[0-9a-f]{64}$'),
    CONSTRAINT text_channel_profiles_user CHECK (octet_length(user_hash) = 32),
    CONSTRAINT text_channel_profiles_channel CHECK (channel ~ '^[a-z][a-z0-9-]{0,31}$'),
    CONSTRAINT text_channel_profiles_locale CHECK (locale ~ '^[A-Za-z0-9-]{0,35}$'),
    CONSTRAINT text_channel_profiles_consent CHECK (consent IN ('', 'granted', 'refused'))
);
-- What the purge removes.
CREATE INDEX text_channel_profiles_age ON text_channel_profiles (organization_id, app_id, updated_at);
-- What a data-subject request finds.
CREATE INDEX text_channel_profiles_users ON text_channel_profiles (app_id, user_hash) WHERE user_hash IS NOT NULL;
SELECT plux_tenant_policy('text_channel_profiles');
SELECT plux_app_policy('text_channel_profiles');
-- The ussd role sees the rows of the one app and environment its transaction
-- names, as in user_data (0080).
CREATE POLICY plux_ussd_one_app ON text_channel_profiles AS RESTRICTIVE
    USING ((NOT plux_in_scope('ussd') AND current_user <> 'plux_ussd')
           OR (app_id = plux_current_app() AND environment_id = plux_current_environment()));

-- The part of the ussd role. It never moves a profile to another person and
-- deletes none.
CREATE FUNCTION plux_ussd_grants_text_channel_profiles() RETURNS void
    LANGUAGE sql
    AS $$
        GRANT SELECT, INSERT ON text_channel_profiles TO plux_ussd;
        GRANT UPDATE (user_hash, locale, consent, updated_at) ON text_channel_profiles TO plux_ussd;
    $$;
SELECT plux_ussd_grants();
