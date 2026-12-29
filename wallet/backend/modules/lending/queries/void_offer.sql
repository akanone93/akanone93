-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

UPDATE lending.offer AS o SET void = true
WHERE o.application_id = $1 AND o.version = $2 AND o.accepted_at IS NULL AND NOT o.void
