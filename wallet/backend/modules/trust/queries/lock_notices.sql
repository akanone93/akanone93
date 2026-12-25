-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH held AS MATERIALIZED (SELECT pg_advisory_xact_lock(7604, 0))
SELECT count(*) FROM held
