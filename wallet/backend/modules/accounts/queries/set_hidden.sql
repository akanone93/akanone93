-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE accounts.link SET hidden = $2 WHERE row_id = $1 AND status <> 'removed'
