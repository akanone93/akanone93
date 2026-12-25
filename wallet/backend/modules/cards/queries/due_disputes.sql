-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT d.id::text FROM cards.dispute AS d
WHERE d.state IN ('raised', 'with_processor', 'evidence_needed') OR d.unsent
    OR (d.state = 'won' AND d.chargeback = 'none') OR (d.credit <> 'none' AND d.back = 'none')
ORDER BY d.id LIMIT 500
