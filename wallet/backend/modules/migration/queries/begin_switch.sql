-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE migration.switch SET state = 'switching', attempt = $2, since_ms = $3
WHERE party_id = $1 AND state = 'old_leading' AND told
