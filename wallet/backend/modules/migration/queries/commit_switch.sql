-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE migration.switch SET state = 'new_leading', switched_ms = $3, back_until_ms = $4, told = false
WHERE party_id = $1 AND state = 'switching' AND attempt = $2 AND since_ms + 10000 >= $3 AND migration.may_switch($1)
