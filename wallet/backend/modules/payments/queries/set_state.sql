-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE payment.biller SET state = $2, state_set_by = $3, state_reason = $4
WHERE id = $1 AND state <> $2 RETURNING state
