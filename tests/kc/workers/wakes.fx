;; => 5
;; K8 step 3.5: the first worker's main task, waiting for a cell or a
;; deadline two seconds off, sleeps in a poll; a process placed on another
;; worker fills the cell 50 ms later, and its telling rings the first
;; worker's doorbell, which ends the poll: the answer comes then, not at
;; the deadline. (Before, the first worker slept on till its deadline.)
(define c (icell int @c) (make-icell))
(define w (addr int @w) (spawn (box int r) (begin (sleep-until (i64+ (clock) (int->i64 50000000))) (icell-put! c 5))))
(pselect ((icell-get c) v v)
         ((sleep-until (i64+ (clock) (int->i64 2000000000))) u -1))
