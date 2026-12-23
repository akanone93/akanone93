-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: AGPL-3.0-only

-- Who may download a stored object (ADR-0117, build log row 368; DEP-041,
-- AST-001, SEC-053). An object is stored under the hash of its bytes, and a
-- hash is no permission: anyone may have the objects that a release sealed
-- in no environment names, a device those of its own environment's releases
-- and of the dev session it is paired with, and a person those of the apps
-- they may read. These tables record which object is whose.
--
-- Expand-only (DEP-030). The versions and releases of an installation that
-- already has some are recorded by the worker, from the stored bundles;
-- object_access says since when the rules are enforced, and until then every
-- object is served as before.

-- The files a version's bundle names in its asset index: every form of every
-- asset, those delivered on demand too. Written with the version.
CREATE TABLE plugin_version_assets (
    plugin_version_id uuid  NOT NULL REFERENCES plugin_versions (id) ON DELETE CASCADE,
    organization_id   uuid  NOT NULL REFERENCES organizations (id) ON DELETE CASCADE,
    sha256            bytea NOT NULL,
    PRIMARY KEY (plugin_version_id, sha256),
    CONSTRAINT plugin_version_assets_hash CHECK (length(sha256) = 32)
);
CREATE INDEX plugin_version_assets_file ON plugin_version_assets (organization_id, sha256);
SELECT plux_tenant_policy('plugin_version_assets');

-- assets_recorded_at is when a version's files were recorded; NULL for a
-- version stored before this migration, or by a server that does not know
-- these tables, until the worker has read its bundle. Such a version is
-- never public.
ALTER TABLE plugin_versions ADD COLUMN assets_recorded_at timestamptz;
CREATE INDEX plugin_versions_unrecorded ON plugin_versions (organization_id, id) WHERE assets_recorded_at IS NULL;

-- The environments a release was made in or delivered to. delivered is set
-- once a channel of the environment was pointed at it or a manifest naming
-- it was signed there; sealed says the environment delivers it encrypted
-- (SEC-053), by its confidentialBundles setting and the release's own flag.
-- environment_id is no reference: a release that was sealed somewhere does
-- not become public because that environment is deleted.
CREATE TABLE release_environments (
    release_id      uuid    NOT NULL REFERENCES releases (id) ON DELETE CASCADE,
    environment_id  uuid    NOT NULL,
    organization_id uuid    NOT NULL REFERENCES organizations (id) ON DELETE CASCADE,
    delivered       boolean NOT NULL DEFAULT false,
    sealed          boolean NOT NULL,
    PRIMARY KEY (release_id, environment_id)
);
CREATE INDEX release_environments_environment ON release_environments (environment_id, release_id);
SELECT plux_tenant_policy('release_environments');

-- The files the current draft of a dev session names, replaced with every
-- push (DEV-010).
CREATE TABLE dev_session_assets (
    session_id      uuid  NOT NULL REFERENCES dev_sessions (id) ON DELETE CASCADE,
    organization_id uuid  NOT NULL REFERENCES organizations (id) ON DELETE CASCADE,
    sha256          bytea NOT NULL,
    PRIMARY KEY (session_id, sha256),
    CONSTRAINT dev_session_assets_hash CHECK (length(sha256) = 32)
);
SELECT plux_tenant_policy('dev_session_assets');
CREATE INDEX dev_session_devices_device ON dev_session_devices (device_id) WHERE revoked_at IS NULL;

-- What makes objects public: a version that a release sealed in no
-- environment holds, or a release whose sealed copies devices download. The
-- identifier is random and says nothing about either, since the public
-- table carries it. Deleting the row takes its objects out of that table.
CREATE TABLE public_grants (
    id                uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    organization_id   uuid NOT NULL REFERENCES organizations (id) ON DELETE CASCADE,
    plugin_version_id uuid UNIQUE REFERENCES plugin_versions (id) ON DELETE CASCADE,
    release_id        uuid UNIQUE REFERENCES releases (id) ON DELETE CASCADE,
    CONSTRAINT public_grants_subject CHECK (num_nonnulls(plugin_version_id, release_id) = 1)
);
CREATE INDEX public_grants_organization ON public_grants (organization_id);
SELECT plux_tenant_policy('public_grants');

-- The objects anyone may download. The lookup knows no organisation, so the
-- table names none, nor an app or a release: a row is an object's kind and
-- hash, once for each grant that makes it public, so that an object two
-- organisations publish stays public when one of them withdraws it.
CREATE TABLE public_objects (
    kind     text  NOT NULL,
    sha256   bytea NOT NULL,
    grant_id uuid  NOT NULL REFERENCES public_grants (id) ON DELETE CASCADE,
    PRIMARY KEY (kind, sha256, grant_id),
    CONSTRAINT public_objects_kind CHECK (kind IN ('assets', 'bundles', 'deltas')),
    CONSTRAINT public_objects_hash CHECK (length(sha256) = 32)
);
CREATE INDEX public_objects_grant ON public_objects (grant_id);

-- A person's download is looked up by the hash of a form of an uploaded
-- file, a device's by the hash of a delta.
CREATE INDEX assets_variants ON assets USING gin (variants jsonb_path_ops);
CREATE INDEX deltas_object ON deltas (organization_id, delta_sha256);

-- Since when the installation enforces these rules: from the start when it
-- holds no version yet, else once the worker has recorded them all. It is
-- never unset. The owner of the table reads past its row-level security for
-- this one question, which no organisation's transaction could answer.
CREATE TABLE object_access (
    singleton   boolean     PRIMARY KEY DEFAULT true,
    enforced_at timestamptz,
    CONSTRAINT object_access_one_row CHECK (singleton)
);
ALTER TABLE plugin_versions NO FORCE ROW LEVEL SECURITY;
INSERT INTO object_access (enforced_at)
SELECT CASE WHEN EXISTS (SELECT 1 FROM plugin_versions) THEN NULL ELSE now() END;
ALTER TABLE plugin_versions FORCE ROW LEVEL SECURITY;
