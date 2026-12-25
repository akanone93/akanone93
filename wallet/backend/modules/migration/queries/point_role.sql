-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT p.role FROM migration.launch_point AS p WHERE p.point = $1 LIMIT 1
