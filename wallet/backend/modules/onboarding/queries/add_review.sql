-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO onboarding.data_review (id, party_id, since, due_on, state)
VALUES ($1, $2, $3::text::date, $3::text::date + $4::integer, 'scheduled')
ON CONFLICT DO NOTHING
