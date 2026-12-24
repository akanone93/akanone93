-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

SELECT count(*) FROM report.download
WHERE run_id = $1 AND ($2::text IS NULL OR staff_id = $2) AND position = 0
LIMIT 1
