-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT json_build_object('id', a.id, 'borrower', a.borrower, 'party_id', a.party_id,
    'acting_for', a.acting_for, 'product_code', a.product_code,
    'product_version', a.product_version, 'currency', a.currency, 'amount', a.amount_minor,
    'term', a.term, 'purpose_code', a.purpose_code, 'payout_target', a.payout_target,
    'answers', a.answers, 'document_refs', a.document_refs,
    'missing_documents', a.missing_documents, 'reason_codes', a.reason_codes,
    'channel', a.channel, 'language', a.language, 'saved_steps', a.saved_steps,
    'data_confirmed', a.data_confirmed, 'state', a.state, 'lifetime_days', a.lifetime_days,
    'expires_at', to_char(a.expires_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS.MS"Z"'),
    'version', a.version)::text,
    a.state IN ('started', 'waiting_documents') AND a.expires_at <= transaction_timestamp()
FROM lending.application AS a
WHERE ($1 = '' OR a.state = $1) AND ($2 = '' OR a.product_code = $2)
    AND ($3 = '' OR a.expires_at < $3::text::timestamptz) AND a.id > $4
ORDER BY a.id LIMIT $5
