-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

UPDATE lending.batch_debit SET state = $3
WHERE loan_id = $1 AND batch_id = $2 AND state = 'sent'
