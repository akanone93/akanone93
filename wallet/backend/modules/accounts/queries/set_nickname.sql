-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE accounts.link SET nickname_sealed = $2 WHERE row_id = $1 AND status <> 'removed'
