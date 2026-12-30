-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

UPDATE lending.loan AS l SET auto_state = 'on', auto_source = $2, auto_partial = $3,
    mandate_ref = $4
WHERE l.id = $1 AND l.state NOT IN ('repaid', 'cancelled', 'written_off')
