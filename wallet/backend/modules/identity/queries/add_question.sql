-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
INSERT INTO identity.question (approval_id, asked_device, channel, browser, place)
VALUES ($1, $2, $3, $4, $5) ON CONFLICT (approval_id) DO NOTHING
