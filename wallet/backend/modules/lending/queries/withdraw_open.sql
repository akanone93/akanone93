-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

UPDATE lending.application SET state = 'withdrawn'
WHERE borrower = $1 AND state NOT IN ('accepted', 'refused', 'withdrawn', 'expired')
