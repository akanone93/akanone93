-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO trust.choice (party_id) VALUES ($1) ON CONFLICT (party_id) DO NOTHING
