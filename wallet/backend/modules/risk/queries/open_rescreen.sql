-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT list, version, position FROM risk.rescreen WHERE NOT done ORDER BY list LIMIT 1
