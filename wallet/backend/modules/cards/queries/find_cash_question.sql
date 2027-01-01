-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT q.content = $3, q.order_id::text FROM cards.cash_question AS q
WHERE q.connector = $1 AND q.request_ref = $2 LIMIT 1
