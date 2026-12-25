-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT party FROM risk.restrict_due WHERE NOT done ORDER BY party LIMIT $1
