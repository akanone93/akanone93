-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

WITH done AS (SELECT report.rebuild($1, $2::text::date, $3, $4::text::jsonb) AS changed)
SELECT changed FROM done
