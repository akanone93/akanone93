-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO onboarding.review_approval (review_id, party_id, first_staff, second_staff, reason_code)
VALUES ($1, $2, $3, $4, $5)
