-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT entry FROM {module}.kit_records WHERE chain = $1 AND seq = $2 LIMIT 1
