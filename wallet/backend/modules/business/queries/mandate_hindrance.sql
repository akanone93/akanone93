-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (SELECT business.mandate_hindrance($1, $2, $3::text::date, $4) AS outcome) SELECT d.outcome FROM done AS d
