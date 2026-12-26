-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO insight.receiver_rule AS r (party_id, receiver_key, category,
    consent_no, set_at)
VALUES ($1, $2, $3, $4, transaction_timestamp())
ON CONFLICT (party_id, receiver_key)
    DO UPDATE SET category = excluded.category, consent_no = excluded.consent_no,
        set_at = excluded.set_at
