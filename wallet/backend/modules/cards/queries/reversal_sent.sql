-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE cards.reversal SET sent = true WHERE connector = $1 AND reversal_ref = $2
