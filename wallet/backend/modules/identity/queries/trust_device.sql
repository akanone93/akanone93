-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
UPDATE identity.device SET state = 'trusted', trusted_at = transaction_timestamp(), trust_basis = $2
WHERE id = $1 AND state = 'registered'
