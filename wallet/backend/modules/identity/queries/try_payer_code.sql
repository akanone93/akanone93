-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
UPDATE identity.payer_code SET wrong_tries = wrong_tries + 1
WHERE approval_id = $1 AND state = 'active'
