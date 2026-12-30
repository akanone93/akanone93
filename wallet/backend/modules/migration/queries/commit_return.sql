-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE migration.switch SET state = 'old_leading', going_back = false, told = false
WHERE party_id = $1 AND state = 'new_leading' AND going_back
