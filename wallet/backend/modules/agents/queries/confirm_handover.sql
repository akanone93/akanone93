-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (SELECT f AS got FROM agents.confirm_handover($1::text::jsonb->>'movement', $1::text::jsonb->>'outlet',
    $1::text::jsonb->>'actor', ($1::text::jsonb->>'identity')::boolean,
    ($1::text::jsonb->>'own')::boolean, ($1::text::jsonb->>'own_limit')::bigint, $2,
    ($1::text::jsonb->>'offset')::bigint) AS f)
SELECT d.got FROM done AS d
