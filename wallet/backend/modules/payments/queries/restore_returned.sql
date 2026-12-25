-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE payment.biller SET state = 'active', state_set_by = 'catalogue', state_reason = NULL
WHERE version = $1 AND state = 'stopped' AND state_set_by = 'catalogue'
