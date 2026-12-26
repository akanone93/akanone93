-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT agents.visits_page($1, $2::text::date, $3::text::uuid)
LIMIT 1
