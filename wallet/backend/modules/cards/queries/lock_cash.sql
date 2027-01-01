-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT to_jsonb(o)::text FROM cards.cash_order AS o WHERE o.id = ANY ($1) ORDER BY o.id FOR UPDATE
