-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH held AS MATERIALIZED (SELECT pg_advisory_xact_lock(7603, hashtext($1::uuid::text)))
SELECT count(*) FROM held
