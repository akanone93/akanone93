-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (SELECT payment.count_resend($1, $2, $3) AS remaining)
SELECT remaining FROM done
