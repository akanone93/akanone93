-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- A cooling-off only grows.
UPDATE identity.access SET security_event = 'new_device', security_event_at = transaction_timestamp(),
    cooling_off_until = greatest(cooling_off_until,
        transaction_timestamp() + make_interval(secs => $2::integer))
WHERE party_id = $1
