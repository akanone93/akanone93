-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT seq, entry FROM {module}.kit_records WHERE chain = $1 AND seq > $2 ORDER BY seq LIMIT 500
