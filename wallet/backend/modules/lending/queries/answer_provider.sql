-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

UPDATE lending.provider_repayment SET state = $2
WHERE movement_id = $1 AND state = 'sending'
