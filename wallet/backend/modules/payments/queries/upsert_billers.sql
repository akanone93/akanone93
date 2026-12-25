-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO payment.biller (id, source, external_code, version, details, ussd_code, category,
    region, kind, currency, minimum, maximum, partial_allowed, overpay_allowed, reads_bill,
    returns_token, returns_receipt, fee_rule_ref)
SELECT g.id, g.source, g.external_code, $2, g.details, g.ussd_code, g.category, g.region, g.kind,
    g.currency, g.minimum, g.maximum, g.partial_allowed, g.overpay_allowed, g.reads_bill,
    g.returns_token, g.returns_receipt, g.fee_rule_ref
FROM jsonb_to_recordset($1::text::jsonb) AS g(id text, source text, external_code text,
    details text, ussd_code text, category text, region text, kind text, currency text,
    minimum bigint, maximum bigint, partial_allowed boolean, overpay_allowed boolean,
    reads_bill boolean, returns_token boolean, returns_receipt boolean, fee_rule_ref text)
ON CONFLICT (source, external_code) DO UPDATE SET version = EXCLUDED.version,
    details = EXCLUDED.details, ussd_code = EXCLUDED.ussd_code, category = EXCLUDED.category,
    region = EXCLUDED.region, kind = EXCLUDED.kind, currency = EXCLUDED.currency,
    minimum = EXCLUDED.minimum, maximum = EXCLUDED.maximum,
    partial_allowed = EXCLUDED.partial_allowed, overpay_allowed = EXCLUDED.overpay_allowed,
    reads_bill = EXCLUDED.reads_bill, returns_token = EXCLUDED.returns_token,
    returns_receipt = EXCLUDED.returns_receipt, fee_rule_ref = EXCLUDED.fee_rule_ref
