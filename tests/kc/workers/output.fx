;; => 7
;; K8 step 3.5: a process placed on another worker writes three thousand
;; lines, more than a pipe holds, then fills the cell its spawner waits
;; for. A write the descriptor cannot take is parked on that worker, which
;; idle looks at it again each millisecond, as at a deadline, and is not
;; quiet meanwhile (before, it idled quiet, and the first worker said a
;; deadlock).
(define done (icell int @c) (make-icell))
(define* lines-out (subr (maxeff (io stdout) spin) (int) unit)
  (lambda (k)
    (if (= k 0)
        #u
        (begin (write-out "a line of output from a process placed on another worker\n") (lines-out (- k 1))))))
(define w (addr int @w) (spawn (box int r) (begin (lines-out 3000) (icell-put! done 7))))
(icell-get done)
