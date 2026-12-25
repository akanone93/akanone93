-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE cards.clearing SET state = 'booked'
WHERE connector = $1 AND clearing_ref = $2 AND state = 'due'
