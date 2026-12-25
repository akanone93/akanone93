-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT s.id, s.body, s.at FROM support.case_statement AS s
WHERE s.subject_id = $1 AND s.kind = 'answer' ORDER BY s.at, s.id LIMIT 20
