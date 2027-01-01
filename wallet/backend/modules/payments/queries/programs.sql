-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT jsonb_strip_nulls(jsonb_build_object('mandateId', p.mandate_id, 'name', p.name,
    'source', jsonb_build_object(CASE p.source_kind WHEN 'wallet' THEN 'walletId' ELSE 'accountId' END,
        p.source_id),
    'most', jsonb_build_object('currencyCode', p.currency, 'minorUnits', p.most::text),
    'period', 'PAYMENT_PROGRAM_PERIOD_' || upper(p.period),
    'periodMost', jsonb_build_object('currencyCode', p.currency, 'minorUnits', p.period_most::text),
    'askAbove', CASE WHEN p.ask_above IS NOT NULL THEN
        jsonb_build_object('currencyCode', p.currency, 'minorUnits', p.ask_above::text) END,
    'merchants', to_jsonb(p.merchants), 'lastDay', p.last_day::text,
    'state', 'PAYMENT_PROGRAM_STATE_' || CASE WHEN p.last_day < $2::text::date THEN 'ENDED'
        ELSE upper(p.state) END))::text
FROM payment.program AS p
WHERE p.party_id = $1 AND ($3::text IS NULL OR p.mandate_id = $3)
ORDER BY p.state, p.created_at DESC, p.mandate_id LIMIT 100
