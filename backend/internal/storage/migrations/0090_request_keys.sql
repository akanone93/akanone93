-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: AGPL-3.0-only

-- The key that signs a device's calls to the application (SEC-110), with
-- what its evidence proved (SEC-037). One per device.
CREATE TABLE device_request_keys (
    device_id            uuid        PRIMARY KEY REFERENCES devices (id) ON DELETE CASCADE,
    organization_id      uuid        NOT NULL REFERENCES organizations (id) ON DELETE CASCADE,
    public_key           bytea       NOT NULL,
    jkt                  text        NOT NULL,
    key_storage          text        NOT NULL,
    attestation_provider text        NOT NULL,
    enrolled_at          timestamptz NOT NULL DEFAULT now()
);
SELECT plux_tenant_policy('device_request_keys');

-- Whether the assertion for an upstream names the keys of the device.
ALTER TABLE gateway_upstreams ADD COLUMN assert_keys boolean NOT NULL DEFAULT false;
