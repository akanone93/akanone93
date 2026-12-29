-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

WITH done AS (SELECT report.erase($1, $2, $3, $4) AS listed)
SELECT listed FROM done
