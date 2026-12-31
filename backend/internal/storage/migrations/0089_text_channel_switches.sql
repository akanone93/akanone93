-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: AGPL-3.0-only

-- Two switches that are off for everything that exists and for all that is new.

-- Whether the app on a phone may send the templates of its plugins (CHN-027).
ALTER TABLE sms_settings ADD COLUMN from_devices boolean NOT NULL DEFAULT false;

-- An institution whose delegate stands on a private network says so for that
-- delegate (SEC-163).
ALTER TABLE ussd_delegates ADD COLUMN allow_private_addresses boolean NOT NULL DEFAULT false,
    ADD CONSTRAINT ussd_delegates_private CHECK (transport = 'https' OR NOT allow_private_addresses);

-- This migration's part of the rights of the database role plux_ussd
-- (DEP-063): it dials the delegate, so it has to know.
CREATE FUNCTION plux_ussd_grants_private_delegates() RETURNS void
    LANGUAGE sql
    AS $$
        GRANT SELECT (allow_private_addresses) ON ussd_delegates TO plux_ussd;
    $$;
SELECT plux_ussd_grants();
