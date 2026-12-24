-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE risk.case_file SET state = 'decided', result = 'no_match', decided_by = 'system',
    revision = revision + 1
WHERE subject = $1 AND kind = 'screening' AND state <> 'decided' AND NOT remember
