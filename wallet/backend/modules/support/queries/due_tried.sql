-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE support.deception_due SET tried_at = transaction_timestamp() WHERE id = ANY ($1)
