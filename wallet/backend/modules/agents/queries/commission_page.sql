-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT agents.commission_page($1, $2::text::uuid)
LIMIT 1
