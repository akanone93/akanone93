-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT agents.cash_book($1, $2, $3::text::date, $4::text::date, $5::text::uuid)
LIMIT 1
