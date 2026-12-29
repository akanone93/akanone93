-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

UPDATE lending.loan AS l SET state = 'disbursing' WHERE l.id = $1 AND l.state = 'accepted'
