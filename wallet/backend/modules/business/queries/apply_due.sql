-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (SELECT business.apply_due($1::text::uuid)::text AS outcome)
SELECT d.outcome FROM done AS d
