-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE support.incoming_claim SET warned = $2 WHERE id = $1 AND warned < $2
