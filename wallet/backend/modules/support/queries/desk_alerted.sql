-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE support.desk_entry SET alerted_at = transaction_timestamp() WHERE id = ANY ($1)
