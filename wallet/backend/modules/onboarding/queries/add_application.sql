-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO onboarding.application (id, kind, party_id, phone, phone_hash, phone_masked,
    device, country, target_level, journey_code, journey_version, state, channel, expires_at,
    acting_party)
VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, 'started', $12, date_trunc('milliseconds', transaction_timestamp()) + $13::bigint * interval '1 millisecond', $14)
ON CONFLICT DO NOTHING RETURNING id
