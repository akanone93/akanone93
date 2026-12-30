-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO staff.proposal (id, kind, directory_ref) VALUES ($1, $2, $3)
ON CONFLICT (kind, directory_ref) DO NOTHING
