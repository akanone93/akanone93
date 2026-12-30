-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT party FROM risk.rating_due WHERE NOT done ORDER BY party LIMIT $1
