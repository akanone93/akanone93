-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE support.dispute SET state = 'deciding', step_by = 'system', step_reason = 'silence'
WHERE state = 'waiting_other_side' AND other_due_at <= transaction_timestamp()
