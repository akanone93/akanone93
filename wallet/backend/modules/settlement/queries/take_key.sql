-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH held AS MATERIALIZED (SELECT pg_advisory_xact_lock(7370, hashtext($1 || ' ' || $2 || ' ' || $3)))
SELECT CASE WHEN r.key IS NULL THEN 'NEW' WHEN r.content = $4 THEN 'SAME' ELSE 'REUSED' END, r.answer
FROM held AS h
LEFT JOIN settlement.request r ON r.caller = $1 AND r.operation = $2 AND r.key = $3
