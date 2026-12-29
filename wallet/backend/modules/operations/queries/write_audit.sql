INSERT INTO operations.audit (seq, id, at, actor_kind, actor_id, role, channel, action,
    subject_ids, party_id, reason_code, result, restriction, previous_hash, hash)
VALUES (1, $1, transaction_timestamp(), $2, $3, $4, $5, $6, $7, $8, $9, $10, $11,
    decode('', 'hex'), decode('', 'hex'))
