-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO migration.reading (taken_at, money_differences, high_incidents, success_ppm,
    crash_ppm, complaints_ppm, support_ppm)
VALUES (transaction_timestamp(), $1, $2, $3, $4, $5, $6)
