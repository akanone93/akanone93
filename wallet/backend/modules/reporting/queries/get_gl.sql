-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

SELECT state, encode(coalesce(control_sum, source_sum), 'hex'),
    CASE WHEN state = 'delivered' THEN receipt_ref END
FROM report.gl_delivery
WHERE business_date = $1::text::date
LIMIT 1
