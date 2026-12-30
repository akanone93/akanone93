-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT to_char(business.today() + n, 'YYYY-MM-DD') FROM generate_series(0, 89) AS n ORDER BY n
LIMIT 90
