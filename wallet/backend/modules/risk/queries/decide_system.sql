-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE risk.case_file SET state = 'decided', result = $2, decided_by = 'system',
    reason_code = $3, proposed_by = NULL, revision = revision + 1
WHERE id = $1 AND state <> 'decided'
