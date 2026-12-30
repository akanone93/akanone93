-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

WITH done AS (SELECT report.fill_cash($1::text::date, $2, $3, $4, $5, $6) AS lines)
SELECT lines FROM done
