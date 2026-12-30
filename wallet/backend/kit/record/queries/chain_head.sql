-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT seq, hash, floor(extract(epoch FROM clock_timestamp()) * 1000)::bigint
FROM {module}.kit_chains WHERE chain = $1 LIMIT 1
