-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT b.details, b.source, b.state, b.external_code, b.version, b.state_set_by, b.fee_rule_ref,
    b.currency, b.minimum, b.maximum, b.partial_allowed, b.overpay_allowed, b.reads_bill,
    b.returns_token, b.returns_receipt
FROM payment.biller b WHERE b.id = $1
LIMIT 1
