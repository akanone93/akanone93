-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO migration.wave AS w (number, institution, state, share_ppm, min_days,
    success_min_ppm, crash_max_ppm, complaints_max_ppm, support_max_ppm)
VALUES ($1, $2, 'planned', $3, $4, $5, $6, $7, $8)
ON CONFLICT (number) DO UPDATE SET institution = excluded.institution,
    share_ppm = excluded.share_ppm, min_days = excluded.min_days,
    success_min_ppm = excluded.success_min_ppm, crash_max_ppm = excluded.crash_max_ppm,
    complaints_max_ppm = excluded.complaints_max_ppm, support_max_ppm = excluded.support_max_ppm
WHERE w.state = 'planned'
