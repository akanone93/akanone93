-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT to_char(h.day, 'YYYY-MM-DD'), h.success_ppm, h.complaints_ppm, h.money_differences,
    h.support_ppm
FROM migration.hypercare AS h WHERE NOT h.sent ORDER BY h.day LIMIT 31
