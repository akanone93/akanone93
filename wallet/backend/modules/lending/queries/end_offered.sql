-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

UPDATE lending.application SET state = 'expired' WHERE id = $1 AND state = 'offered'
