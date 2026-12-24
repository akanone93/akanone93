-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE support.desk_entry SET delivered_at = transaction_timestamp() WHERE id = $1
