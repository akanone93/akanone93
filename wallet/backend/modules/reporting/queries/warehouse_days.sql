-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

SELECT n.day::text FROM report.nightly n
WHERE n.day > coalesce((SELECT max(w.day) FROM report.warehouse_batch w), '-infinity')
ORDER BY n.day
LIMIT 31
