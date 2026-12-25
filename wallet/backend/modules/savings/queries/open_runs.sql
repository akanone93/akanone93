-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT jsonb_build_object('rule', x.rule_id, 'key', x.period_key, 'state', x.state,
    'amount', x.amount, 'sent', x.sent_at IS NOT NULL)::text
FROM savings.rule_run AS x
WHERE x.state IN ('due', 'claimed')
ORDER BY x.state = 'due', x.business_date, x.rule_id, x.period_key
LIMIT 500
