-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

SELECT migration.totals_hash($1), migration.signatures($1), migration.unexplained($1), migration.balanced($1)
LIMIT 1
