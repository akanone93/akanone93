SELECT a.id, a.action, a.subject_id, a.party_id, a.class, a.preparer, a.key, a.reason, a.change_id, a.subject_mark, a.state
FROM operations.action AS a WHERE a.preparer = $1 AND a.key = $2
LIMIT 1
