-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE payment.debit SET state = 'given_back', returned_by = 'network'
WHERE external_ref = $1 AND state = 'executed' AND claimed_on IS NULL
