-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

UPDATE lending.bureau_record SET state = $3, decided_by = $4
WHERE loan_id = $1 AND period = $2 AND state = 'disputed'
