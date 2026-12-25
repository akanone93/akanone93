-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT chain, part, seq FROM {module}.kit_chains WHERE sent < seq ORDER BY chain LIMIT 1000
