-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE accounts.link SET status = 'removed' WHERE row_id = $1 AND status <> 'removed'
