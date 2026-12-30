-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT n.at_ms FROM migration.notice AS n WHERE n.mark = $1
LIMIT 1
