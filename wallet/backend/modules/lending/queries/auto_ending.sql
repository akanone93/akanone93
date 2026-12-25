-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

UPDATE lending.loan AS l SET auto_state = 'ending' WHERE l.id = $1 AND l.auto_state = 'on'
