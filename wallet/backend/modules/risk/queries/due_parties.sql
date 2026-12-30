-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT party, cause FROM risk.screen_due WHERE NOT done ORDER BY party LIMIT $1
