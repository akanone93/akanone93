-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO transfer.request_key (caller, operation, key, content_hash)
VALUES ($1, $2, $3, $4) ON CONFLICT (caller, operation, key) DO NOTHING
