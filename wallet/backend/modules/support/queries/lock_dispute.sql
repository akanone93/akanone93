-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT d.id FROM support.dispute AS d WHERE d.id = ANY ($1) ORDER BY d.id FOR UPDATE
