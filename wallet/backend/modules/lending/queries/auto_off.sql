-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

UPDATE lending.loan AS l SET auto_state = 'off', mandate_ref = NULL
WHERE l.id = $1 AND l.auto_state = 'ending'
