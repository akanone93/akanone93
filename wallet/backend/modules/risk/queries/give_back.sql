-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE risk.case_file SET state = 'open', assigned_to = NULL, revision = revision + 1
WHERE state = 'assigned' AND touched_at < transaction_timestamp() - $1::int * interval '1 second'
