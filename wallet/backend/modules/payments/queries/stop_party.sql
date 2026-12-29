-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO payment.stopped_party (party_id, stopped) VALUES ($1, $2)
ON CONFLICT (party_id) DO UPDATE SET stopped = EXCLUDED.stopped, changed_at = transaction_timestamp()
