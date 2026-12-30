-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE risk.case_file SET raised_at = transaction_timestamp(), revision = revision + 1
WHERE state NOT IN ('decided', 'waiting') AND raised_at IS NULL
    AND due_at <= transaction_timestamp() AND (kind <> 'held_movement' OR stays)
