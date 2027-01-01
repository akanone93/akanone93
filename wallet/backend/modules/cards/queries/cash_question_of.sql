-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT q.connector, q.request_ref FROM cards.cash_question AS q
WHERE q.order_id = $1::text::uuid LIMIT 1
