SELECT a.approval_id FROM movement.approval AS a
WHERE a.movement_id = $1 AND a.decision = 'approve'
