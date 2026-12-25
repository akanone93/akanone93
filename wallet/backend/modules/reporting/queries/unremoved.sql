-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

SELECT r.id, r.file_ref, r.parts FROM report.run r
WHERE r.state = 'expired' AND NOT EXISTS (SELECT 1 FROM report.file_gone g WHERE g.run_id = r.id)
ORDER BY r.id
LIMIT 100
