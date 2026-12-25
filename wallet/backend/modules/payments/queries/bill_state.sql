-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (SELECT payment.bill_state($1, $2, $3, $4, $5) AS word)
SELECT word FROM done
