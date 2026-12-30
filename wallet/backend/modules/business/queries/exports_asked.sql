-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT e.id::text, e.wallet_id, e.from_date::text, e.to_date::text, e.format
FROM business.export e WHERE e.content IS NULL ORDER BY e.id LIMIT 100
