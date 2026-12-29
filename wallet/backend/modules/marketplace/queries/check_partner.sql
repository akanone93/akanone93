-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE market.partner SET state = 'checking', reason_code = 'in_review', changed_by = 'system'
WHERE id = $1 AND state = 'applied'
