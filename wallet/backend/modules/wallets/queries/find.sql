-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT id, kind, purpose, owner_ref, currency, number, state, signing, account_id
FROM wallet.wallet WHERE id = ANY ($1)
LIMIT 100
