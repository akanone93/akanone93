-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT coalesce((SELECT jsonb_object_agg(v.key, v.value) FROM business.option v WHERE v.account_id = $1), '{}')::text
LIMIT 1
