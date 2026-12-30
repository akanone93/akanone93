-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- The keys of a phone that an enrolment names, whether the guard has entered them or not.
SELECT kind, public_key, thumbprint FROM identity.device_key
WHERE device_id = $1 AND ended_at IS NULL AND guard_state <> 'refused'
LIMIT 2
