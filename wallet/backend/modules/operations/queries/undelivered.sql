SELECT a.seq, a.hash, jsonb_build_array(a.seq, a.id,
        (extract(epoch FROM a.at) * 1000000)::bigint, a.actor_kind, a.actor_id, a.role,
        a.channel, a.action, a.subject_ids, a.party_id, a.reason_code, a.reason_ref,
        a.result, a.old_state, a.new_state, a.restriction, a.cause_id,
        encode(a.previous_hash, 'hex'))::text,
    floor(extract(epoch FROM clock_timestamp() - a.at))::bigint
FROM operations.audit AS a
WHERE a.seq > coalesce((SELECT max(d.seq) FROM operations.delivery AS d), 0)
ORDER BY a.seq
LIMIT 500
