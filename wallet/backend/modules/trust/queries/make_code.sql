-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO trust.stop_code (party_id, code_mac) VALUES ($1, $2)
ON CONFLICT (party_id) DO UPDATE SET code_mac = $2, created_at = transaction_timestamp(),
    last_used_at = NULL
RETURNING created_at
