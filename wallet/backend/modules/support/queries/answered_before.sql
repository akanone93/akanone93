-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT EXISTS (SELECT 1 FROM support.case_step AS s
    WHERE s.subject_id = $1 AND s.step = 'answered' AND s.actor = $2)
LIMIT 1
