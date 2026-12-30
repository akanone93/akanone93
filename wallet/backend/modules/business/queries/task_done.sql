-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (SELECT business.task_done($1::text::uuid)::text AS outcome)
SELECT coalesce(d.outcome, '') FROM done AS d
