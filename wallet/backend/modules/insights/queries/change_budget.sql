-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE insight.budget SET amount = $3, carry_over = $4, state = $5, etag = etag + 1
WHERE party_id = $1 AND id = $2::text::uuid
