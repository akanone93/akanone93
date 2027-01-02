-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT jsonb_build_object('reference', f.connector || ':' || f.clearing_ref, 'card', f.card_id,
    'shop', a.merchant_label, 'amount_currency', f.amount_currency, 'amount', f.amount_minor,
    'currency', f.currency, 'billing', f.billing_minor, 'fee', f.fee_minor, 'rate', f.rate,
    'reference_rate', f.reference_rate, 'margin', f.billing_minor - f.fee_minor - f.reference_minor,
    'cleared_ms', f.cleared_ms)::text
FROM cards.foreign_payment AS f LEFT JOIN cards.authorisation AS a ON a.id = f.authorisation_id
WHERE f.holder = $1 AND f.cleared_ms >= $2 AND f.cleared_ms < $3
ORDER BY f.cleared_ms DESC, f.clearing_ref DESC LIMIT 100 OFFSET $4
