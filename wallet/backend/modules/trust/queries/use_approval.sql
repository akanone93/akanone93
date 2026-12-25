-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO trust.used_approval (approval_id, purpose) VALUES ($1, $2)
ON CONFLICT (approval_id) DO NOTHING
