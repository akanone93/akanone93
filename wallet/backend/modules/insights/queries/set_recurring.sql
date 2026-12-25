-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE insight.recurring SET state = $3
WHERE party_id = $1 AND id = $2::text::uuid AND state = 'detected'
RETURNING state
