-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- A lift that a request has begun is noted with its key in the same transaction. A repeat
-- after the program stopped then begins no second lift and is not refused for the own one
-- (VER-050). The note is never taken back.
ALTER TABLE trust.request ADD COLUMN lift_begun boolean NOT NULL DEFAULT false;
