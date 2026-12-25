-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE {module}.kit_records SET monitored_at = clock_timestamp()
WHERE chain = $1 AND seq = $2 AND monitored_at IS NULL
