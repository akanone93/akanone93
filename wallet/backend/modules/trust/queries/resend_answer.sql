-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE trust.warning_answer SET pass_hash = $3
WHERE quote_id = $1 AND warning = $2 AND answer IS NOT NULL AND recorded_at IS NULL
