-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO onboarding.document (id, application_id, step, kind, media, object_ref, hash,
    captured_by, delete_after)
VALUES ($1, $2, $3, $4, $5, $6, $7, 'applicant', to_date($8, 'YYYY-MM-DD'))
