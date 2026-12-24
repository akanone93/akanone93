-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: AGPL-3.0-only

-- What the api role notes when it serves releases to server runtimes
-- (USSD-033, USSD-034, SEC-053, ADR-0125). Expand-only: rows and code of the
-- previous version stay valid.

-- The runtimes that were given the content key of a confidential release, so
-- that every replica together writes one audit entry for each.
CREATE TABLE server_runtime_content_keys (
    release_id      uuid        NOT NULL REFERENCES releases (id) ON DELETE CASCADE,
    runtime_id      uuid        NOT NULL REFERENCES server_runtimes (id) ON DELETE CASCADE,
    organization_id uuid        NOT NULL REFERENCES organizations (id) ON DELETE CASCADE,
    delivered_at    timestamptz NOT NULL,
    PRIMARY KEY (release_id, runtime_id)
);
CREATE INDEX server_runtime_content_keys_runtime ON server_runtime_content_keys (runtime_id);
CREATE INDEX server_runtime_content_keys_organization ON server_runtime_content_keys (organization_id);
SELECT plux_tenant_policy('server_runtime_content_keys');

-- A runtime asks for a bundle by its hash.
CREATE INDEX release_confidential_bundles_bundle ON release_confidential_bundles (organization_id, bundle_sha256);
