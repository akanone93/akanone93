-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

UPDATE lending.bureau_record SET state = $4
WHERE loan_id = $1 AND period = $2 AND number = $3 AND state = 'pending'
