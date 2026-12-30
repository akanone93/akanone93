-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT greatest(0, $2::int - extract(epoch FROM paused_total))::bigint
FROM risk.case_file WHERE id = $1 LIMIT 1
