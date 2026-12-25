-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT r.state, r.auto_id, r.number, r.bill_key, r.amount, r.currency,
    to_char(r.pay_date, 'YYYY-MM-DD'), r.attempt, r.answer, a.saved_id, a.party_id, a.biller_id,
    a.reference_ref, a.reference_hash,
    concat_ws(' ', a.state, a.source_kind, a.source_id, a.mandate_id, a.amount_limit::text),
    concat_ws(' ', p.state, p.quote_id, p.end_cause)
FROM payment.auto_run r JOIN payment.auto_pay a ON a.id = r.auto_id
LEFT JOIN payment.purchase p ON p.id = r.purchase_id
WHERE r.id = $1
LIMIT 1
