-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT DISTINCT ON (d.funding_ref) d.id::text, d.card_id, d.holder, d.funding_ref, d.currency
FROM cards.debt AS d WHERE d.state = 'open' ORDER BY d.funding_ref, d.created_ms, d.id LIMIT 200
