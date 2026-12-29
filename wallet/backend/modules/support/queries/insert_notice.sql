-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO support.service_notice
    (id, services, channels, from_at, expected_until)
VALUES ($1, $2, $3, $4, $5)
