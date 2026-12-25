-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- Paying in a shop (§2.4, PMT-060 to PMT-066). A shop payment is a purchase of the kind
-- `merchant`; a single-use code is held by one purchase at a time and paid once.

ALTER TABLE payment.purchase
    DROP CONSTRAINT purchase_kind_check,
    ADD CONSTRAINT purchase_kind_check
        CHECK (kind IN ('bill', 'prepaid', 'airtime', 'data', 'merchant')),
    ALTER biller_id DROP NOT NULL,
    ALTER target_ref DROP NOT NULL,
    ALTER target_hash DROP NOT NULL,
    ALTER target_masked DROP NOT NULL,
    ADD merchant_id text CHECK (merchant_id ~ '^mer_[0-9a-z]{26}$'),
    ADD shop_id text CHECK (shop_id ~ '^sto_[0-9a-z]{26}$'),
    ADD till_id text CHECK (till_id ~ '^til_[0-9a-z]{26}$'),
    ADD code_id text CHECK (code_id ~ '^(qrc|lnk|til)_[0-9a-z]{26}$'),
    ADD single_use boolean NOT NULL DEFAULT false,
    ADD tip bigint NOT NULL DEFAULT 0,
    ADD note_ref text CHECK (note_ref ~ '^nte_[0-9a-z]{26}$'),
    -- The tip is part of the amount and at most the price (PMT-066).
    ADD CONSTRAINT purchase_tip CHECK (tip >= 0 AND (tip = 0 OR (kind = 'merchant'
        AND tip <= amount - tip))),
    ADD CONSTRAINT purchase_shop CHECK (
        (kind = 'merchant') = (merchant_id IS NOT NULL)
        AND (kind = 'merchant') = (shop_id IS NOT NULL)
        AND (kind = 'merchant') = (code_id IS NOT NULL)
        AND (kind = 'merchant') = (biller_id IS NULL)
        AND (kind = 'merchant') = (target_ref IS NULL)
        AND (kind = 'merchant') = (target_hash IS NULL)
        AND (kind = 'merchant') = (target_masked IS NULL));
CREATE UNIQUE INDEX purchase_single_code ON payment.purchase (code_id)
    WHERE single_use AND state IN ('prepared', 'submitted', 'succeeded');

DROP TRIGGER admit ON payment.purchase;
CREATE TRIGGER admit BEFORE INSERT ON payment.purchase
    FOR EACH ROW WHEN (NEW.kind <> 'merchant') EXECUTE FUNCTION payment.admit_purchase();

CREATE FUNCTION payment.admit_shop() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF NEW.state <> 'prepared' OR NEW.movement_id IS NOT NULL THEN
        RAISE EXCEPTION 'a purchase begins prepared' USING ERRCODE = 'WC003';
    END IF;
    NEW.created_at := transaction_timestamp();
    NEW.settled_at := transaction_timestamp();
    IF NEW.quote_expires_at <= transaction_timestamp() OR NEW.returns_token
        OR payment.bill_state(NEW.bill_key, NEW.party_id, NEW.numbered, NEW.partial, NULL)
            <> 'free' THEN
        RAISE EXCEPTION 'the code cannot be paid' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER admit_shop BEFORE INSERT ON payment.purchase
    FOR EACH ROW WHEN (NEW.kind = 'merchant') EXECUTE FUNCTION payment.admit_shop();

CREATE FUNCTION payment.guard_shop() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF ROW(NEW.merchant_id, NEW.shop_id, NEW.till_id, NEW.code_id, NEW.single_use, NEW.tip,
        NEW.note_ref) IS DISTINCT FROM ROW(OLD.merchant_id, OLD.shop_id, OLD.till_id,
        OLD.code_id, OLD.single_use, OLD.tip, OLD.note_ref) THEN
        RAISE EXCEPTION 'what was asked for stays' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard_shop BEFORE UPDATE ON payment.purchase
    FOR EACH ROW EXECUTE FUNCTION payment.guard_shop();
