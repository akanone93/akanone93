-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (SELECT business.start_release($1::text::uuid, $2::text::date)::text AS outcome) SELECT d.outcome FROM done AS d
