-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE trust.stop_code SET last_used_at = transaction_timestamp() WHERE party_id = $1
