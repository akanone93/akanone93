-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE support.dispute SET state = 'deciding', step_by = 'system', step_reason = 'appealed'
WHERE id = $1 AND state = 'appealed'
