-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT id FROM operations.filter WHERE owner = $1 AND name = $2 AND NOT ended LIMIT 1
