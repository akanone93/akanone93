-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
SELECT coalesce(cooling_off_until > transaction_timestamp(), false), cooling_off_until
FROM identity.access WHERE party_id = $1
LIMIT 1
