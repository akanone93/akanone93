-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO trust.put_off (party_id, point, until)
VALUES ($1, $2, transaction_timestamp() + interval '90 days')
ON CONFLICT (party_id, point) DO UPDATE SET until = transaction_timestamp() + interval '90 days'
RETURNING until
