-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO trust.protection (party_id) VALUES ($1) ON CONFLICT (party_id) DO NOTHING
