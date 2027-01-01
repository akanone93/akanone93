-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE payment.program_payment SET quote_id = $2
WHERE id = $1 AND state = 'sending' AND quote_id IS NULL
