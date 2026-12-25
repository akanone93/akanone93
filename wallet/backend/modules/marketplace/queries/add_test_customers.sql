-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO market.test_customer (partner_id, customer_no, currency, balance)
SELECT $1, 'test-' || n, $2, $3 FROM generate_series(1::bigint, $4) AS n
