-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT id, report_id, request, sealed FROM trust.report_fact
WHERE report_id = ANY($1) ORDER BY report_id, at, id
LIMIT 2000
