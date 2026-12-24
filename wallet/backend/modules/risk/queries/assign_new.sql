-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE risk.case_file SET state = 'assigned', assigned_to = $2, revision = revision + 1
WHERE id = $1 AND state = 'open'
