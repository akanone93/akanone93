-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT op, answer, refused FROM wallet.kit_requests WHERE key = $1 AND principal = $2
LIMIT 2
