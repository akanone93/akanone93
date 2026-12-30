-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

SELECT business_date::text FROM report.gl_delivery
WHERE state = 'blocked' AND NOT alerted
ORDER BY business_date
LIMIT 31
