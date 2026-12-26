-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

UPDATE lending.posting AS p SET state = $4
WHERE p.loan_id = $1 AND p.origin = $2 AND p.number = $3 AND p.state = 'open'
