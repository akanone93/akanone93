-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO onboarding.verification (id, application_id, step, kind, result)
VALUES ($1, $2, $3, $4, 'requested')
ON CONFLICT (application_id, step) WHERE result = 'requested' DO NOTHING RETURNING id
