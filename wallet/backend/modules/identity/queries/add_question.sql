-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
INSERT INTO identity.question (approval_id, asked_device, channel)
VALUES ($1, $2, $3) ON CONFLICT (approval_id) DO NOTHING
