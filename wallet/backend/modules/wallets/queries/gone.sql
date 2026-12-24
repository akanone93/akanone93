-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT party_id FROM wallet.gone WHERE party_id = ANY ($1) LIMIT 1
