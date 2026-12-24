-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: AGPL-3.0-only

-- The short codes of organisations, what they open, and the settings of an
-- app on the USSD channel (USSD-012 to USSD-014, CHN-024, ADR-0131). They are
-- run-time configuration, so none of it is in a release. Expand-only: rows
-- and code of the previous version stay valid.
--
-- The 'ussd' scope is what the ussd role runs under: a dial names a code and
-- not an organisation, so the role reads these tables across organisations.
-- It may write only what a dial that proves a code needs.

-- A code an organisation has registered. It belongs to one organisation in
-- its country, and opens nothing until it is active.
CREATE TABLE short_codes (
    id              uuid        PRIMARY KEY,
    organization_id uuid        NOT NULL REFERENCES organizations (id) ON DELETE CASCADE,
    code            text        NOT NULL,
    country         text        NOT NULL,
    state           text        NOT NULL DEFAULT 'unproven',
    proof           text,
    -- What the operator's confirmation is called, for a proof by operator.
    proof_reference text        NOT NULL DEFAULT '',
    -- The connection that serves the code. The table of connections arrives
    -- with a later migration, which adds the foreign key.
    adapter_id      uuid,
    description     text        NOT NULL DEFAULT '',
    decision_note   text        NOT NULL DEFAULT '',
    created_by      text        NOT NULL,
    decided_by      text        NOT NULL DEFAULT '',
    created_at      timestamptz NOT NULL DEFAULT now(),
    proven_at       timestamptz,
    decided_at      timestamptz,
    CONSTRAINT short_codes_code_form CHECK (code ~ '^[0-9]{2,8}$'),
    CONSTRAINT short_codes_country_form CHECK (country ~ '^[A-Z]{2}$'),
    CONSTRAINT short_codes_state CHECK (state IN ('unproven', 'proven', 'active', 'refused')),
    CONSTRAINT short_codes_proof CHECK (proof IN ('dial', 'operator')),
    -- No code serves without a proof of ownership.
    CONSTRAINT short_codes_proven CHECK (state = 'unproven' OR (proof IS NOT NULL AND proven_at IS NOT NULL))
);
-- Two organisations never hold one code; a refused claim holds nothing.
CREATE UNIQUE INDEX short_codes_country_code ON short_codes (country, code) WHERE state <> 'refused';
-- A dial that arrives through a connection means one code.
CREATE UNIQUE INDEX short_codes_adapter_code ON short_codes (adapter_id, code) WHERE adapter_id IS NOT NULL AND state <> 'refused';
CREATE INDEX short_codes_organization ON short_codes (organization_id, id);
CREATE INDEX short_codes_code ON short_codes (code);
SELECT plux_tenant_policy('short_codes');
CREATE POLICY plux_ussd_read ON short_codes FOR SELECT USING (plux_in_scope('ussd'));
CREATE POLICY plux_ussd_prove ON short_codes FOR UPDATE
    USING (plux_in_scope('ussd') AND state = 'unproven')
    WITH CHECK (plux_in_scope('ussd') AND state = 'proven' AND proof = 'dial');

-- The one-time number a code waits for, one per code. Only its hash is
-- kept, and the row goes when the number is used or replaced.
CREATE TABLE short_code_proofs (
    short_code_id   uuid        PRIMARY KEY REFERENCES short_codes (id) ON DELETE CASCADE,
    organization_id uuid        NOT NULL REFERENCES organizations (id) ON DELETE CASCADE,
    token_hash      bytea       NOT NULL,
    expires_at      timestamptz NOT NULL,
    attempts        integer     NOT NULL DEFAULT 0,
    created_at      timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT short_code_proofs_hash CHECK (octet_length(token_hash) = 32)
);
SELECT plux_tenant_policy('short_code_proofs');
CREATE POLICY plux_ussd_read ON short_code_proofs FOR SELECT USING (plux_in_scope('ussd'));
CREATE POLICY plux_ussd_attempt ON short_code_proofs FOR UPDATE USING (plux_in_scope('ussd'));
CREATE POLICY plux_ussd_used ON short_code_proofs FOR DELETE USING (plux_in_scope('ussd'));

-- The version of a code's routes, which are replaced as one set, and the
-- title of its menu.
CREATE TABLE short_code_route_sets (
    short_code_id   uuid        PRIMARY KEY REFERENCES short_codes (id) ON DELETE CASCADE,
    organization_id uuid        NOT NULL REFERENCES organizations (id) ON DELETE CASCADE,
    version         bigint      NOT NULL,
    menu_title      jsonb       NOT NULL DEFAULT '{}',
    updated_at      timestamptz NOT NULL DEFAULT now(),
    updated_by      text        NOT NULL
);
SELECT plux_tenant_policy('short_code_route_sets');
CREATE POLICY plux_ussd_read ON short_code_route_sets FOR SELECT USING (plux_in_scope('ussd'));

-- What a code, an entry of its menu or a sub-code opens. Every route goes
-- through an app, which gives identity, language, settings and data, so only
-- a sub-code may name a plugin or a page (USSD-013).
CREATE TABLE short_code_routes (
    id              uuid        PRIMARY KEY,
    short_code_id   uuid        NOT NULL REFERENCES short_codes (id) ON DELETE CASCADE,
    organization_id uuid        NOT NULL REFERENCES organizations (id) ON DELETE CASCADE,
    kind            text        NOT NULL,
    sub_code        text        NOT NULL DEFAULT '',
    position        integer     NOT NULL DEFAULT 0,
    app_id          uuid        NOT NULL REFERENCES apps (id) ON DELETE CASCADE,
    environment_id  uuid        NOT NULL REFERENCES environments (id) ON DELETE CASCADE,
    plugin_key      text        NOT NULL DEFAULT '',
    route           text        NOT NULL DEFAULT '',
    label           jsonb       NOT NULL DEFAULT '{}',
    hidden          boolean     NOT NULL DEFAULT false,
    CONSTRAINT short_code_routes_kind CHECK (kind IN ('root', 'menu', 'sub')),
    CONSTRAINT short_code_routes_sub_code CHECK ((kind = 'sub') = (sub_code <> '')),
    CONSTRAINT short_code_routes_through_app CHECK (kind = 'sub' OR (plugin_key = '' AND route = '')),
    CONSTRAINT short_code_routes_one_target CHECK (plugin_key = '' OR route = '')
);
CREATE UNIQUE INDEX short_code_routes_sub ON short_code_routes (short_code_id, sub_code) WHERE kind = 'sub';
CREATE UNIQUE INDEX short_code_routes_root ON short_code_routes (short_code_id) WHERE kind = 'root';
CREATE INDEX short_code_routes_code ON short_code_routes (short_code_id, position);
CREATE INDEX short_code_routes_app ON short_code_routes (app_id);
CREATE INDEX short_code_routes_environment ON short_code_routes (environment_id);
SELECT plux_tenant_policy('short_code_routes');
SELECT plux_app_policy('short_code_routes');
CREATE POLICY plux_ussd_read ON short_code_routes FOR SELECT USING (plux_in_scope('ussd'));

-- An app's run-time settings on the channel in one environment; no row means
-- the defaults. Pausing is here and not in a release, so that it takes effect
-- at once and leaves the other channels alone (CHN-024).
CREATE TABLE ussd_settings (
    app_id          uuid        NOT NULL REFERENCES apps (id) ON DELETE CASCADE,
    environment_id  uuid        NOT NULL REFERENCES environments (id) ON DELETE CASCADE,
    organization_id uuid        NOT NULL REFERENCES organizations (id) ON DELETE CASCADE,
    version         bigint      NOT NULL,
    paused          boolean     NOT NULL DEFAULT false,
    paused_message  jsonb       NOT NULL DEFAULT '{}',
    updated_at      timestamptz NOT NULL DEFAULT now(),
    updated_by      text        NOT NULL,
    PRIMARY KEY (app_id, environment_id)
);
CREATE INDEX ussd_settings_environment ON ussd_settings (environment_id);
SELECT plux_tenant_policy('ussd_settings');
SELECT plux_app_policy('ussd_settings');
CREATE POLICY plux_ussd_read ON ussd_settings FOR SELECT USING (plux_in_scope('ussd'));

-- An app in the trash keeps its rows until it is purged, and its routes must
-- not serve meanwhile; its name is the menu entry's text where the entry has
-- none in a language.
CREATE POLICY plux_ussd_read ON apps FOR SELECT USING (plux_in_scope('ussd'));
