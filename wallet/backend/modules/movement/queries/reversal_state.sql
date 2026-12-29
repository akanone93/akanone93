-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT given, funds, rule FROM movement.reversal_state($1) LIMIT 1
