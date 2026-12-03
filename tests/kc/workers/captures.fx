;; => 42
;; K8 step 3.3: a process placed on another worker fills an I-cell it
;; captured, a local of its spawner's, which the spawner waits for. The
;; task is promoted into the shared space, not copied (3.1 copied it, and
;; the copy's cell was another, which its spawner never saw filled).
(let ((c (the (icell int @r) (make-icell))))
  (let ((p (spawn (box unit p) (icell-put! c 42))))
    (icell-get c)))
