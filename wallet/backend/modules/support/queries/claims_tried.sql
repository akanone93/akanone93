-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE support.incoming_claim SET tried_at = transaction_timestamp() WHERE id = ANY ($1)
