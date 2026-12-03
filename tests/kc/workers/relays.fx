;; => 1100
;; K8 step 3.6: monitored processes placed on other workers, their
;; handlers kept where they were spawned (`on-fail` need not cross). The
;; first worker's main task waits for the collector's total, nothing
;; runnable there; one worker fails 50 ms later, and its failure, relayed
;; back to the first worker (Fixpt's `%sched` 57, 58), wakes it, which
;; sends the collector `(failed "late")`: an answer, not a deadlock. The
;; other succeeds, its handler dropped where it was kept.
(define-type report (sumof (ok int) (failed string)))
(define total (icell int @c) (make-icell))
(define collector (addr report @p)
  (spawn (box report r)
    (letrec ((go (subr (maxeff (receive r) (init @c) nondet spin) (int int) unit)
               (lambda (n score)
                 (if (= n 2)
                     (icell-put! total score)
                     (tagcase (receive box)
                       (ok v (go (+ n 1) (+ score v)))
                       (failed m (go (+ n 1) (+ score (if (string=? m "late") 1000 50)))))))))
      (go 0 0))))
(define* failed (subr pure (string) report) (lambda (m) (sum failed m)))
(define* work (subr (maxeff spin nondet (io clock)) (int) int)
  (lambda (k)
    (if (= k 0)
        (begin (sleep-until (i64+ (clock) (int->i64 50000000))) (error "late"))
        k)))
(define* start (subr (maxeff (alloc @w) (send @p) spin nondet (io clock)) () (addr int @w))
  (lambda ()
    (spawn-monitored collector failed (box int r) (send collector (sum ok (work (receive box)))))))
(define w1 (addr int @w) (start))
(define w2 (addr int @w) (start))
(send w1 0)
(send w2 100)
(icell-get total)
