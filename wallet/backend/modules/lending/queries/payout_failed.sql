-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

UPDATE lending.loan AS l SET state = 'cancelled', failure_code = $2
WHERE l.id = $1 AND l.state = 'disbursing'
