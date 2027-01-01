-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO cards.cash_question (connector, request_ref, content, order_id, asked_ms)
VALUES ($1, $2, $3, $4::text::uuid, $5)
