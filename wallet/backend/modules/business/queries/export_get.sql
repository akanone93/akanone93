-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT e.id::text, e.content, e.content_hash, e.format FROM business.export e
WHERE e.account_id = $1 AND e.wallet_id = ANY ($2) AND e.id::text = $3
LIMIT 1
