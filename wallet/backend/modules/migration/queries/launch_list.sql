-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT p.no, p.point, EXISTS (SELECT FROM migration.launch_signature AS s
    WHERE s.institution = $2 AND s.point = p.point)
FROM migration.launch_point AS p WHERE p.no > $1 ORDER BY p.no LIMIT $3
