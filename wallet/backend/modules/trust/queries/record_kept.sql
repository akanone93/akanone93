-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE trust.kept_amount AS k SET state = 'kept', amount = $3::bigint, currency = $4, restriction_id = $5,
    ends_at = $6, check_at = $6
FROM trust.report_payment AS p, trust.fraud_report AS r
WHERE k.report_id = $1 AND k.movement_id = $2 AND k.state = 'asked'
    AND p.report_id = k.report_id AND p.movement_id = k.movement_id AND r.id = k.report_id
    AND (r.state = 'open' OR r.result IS NOT DISTINCT FROM 'confirmed')
    AND $3::bigint > 0 AND $3::bigint <= p.amount AND $4 = p.currency
    AND $6 <= transaction_timestamp() + k.keep_time * interval '1 second'
RETURNING k.receiver_id
