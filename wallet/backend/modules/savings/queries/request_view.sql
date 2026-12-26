-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT v FROM savings.request_view($1, $2) AS v WHERE v IS NOT NULL LIMIT 1
