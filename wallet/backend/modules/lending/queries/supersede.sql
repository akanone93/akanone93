-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

UPDATE lending.allowance AS a SET state = 'superseded'
WHERE a.currency = $1 AND a.state = 'held'
