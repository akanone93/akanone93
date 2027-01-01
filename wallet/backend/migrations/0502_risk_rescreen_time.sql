-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- RSK-064: when the comparison of all parties with a new list began. Staff learn when it has not
-- ended within `risk.rescreenTime`. A run that stands open now counts from this migration on.

ALTER TABLE risk.rescreen ADD COLUMN started_at timestamptz NOT NULL DEFAULT now();
COMMENT ON COLUMN risk.rescreen.started_at IS
    'When the list was updated and the comparison began.';
