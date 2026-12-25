SELECT a.id, (extract(epoch FROM a.at) * 1000)::bigint, a.actor_id, a.action, a.result, a.subject_ids
FROM operations.audit AS a WHERE a.restriction = '' ORDER BY a.seq DESC LIMIT $1
