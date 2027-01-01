-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT o.id FROM payment.program_payment AS o
WHERE o.mandate_id = $1 AND o.state = 'waiting' LIMIT 1
