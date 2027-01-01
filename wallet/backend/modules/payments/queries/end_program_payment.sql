-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE payment.program_payment SET state = $3, reason = $4
WHERE id = $1 AND state = $2
