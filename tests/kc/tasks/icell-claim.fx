;; => 1033
;; A put claims its I-cell (K8, docs/research/k8-threads.md, "Claimed at
;; the put"): the second writer fails at its put, as Fixpt's, and every
;; reader sees the value kept; waiters run in the order they began to
;; wait (each tells a counter, 10 times the first's then the second's,
;; each `k` plus the cell's value); `race`'s fill-if-empty claims the same
;; way, its loss ignored; and `flush` makes the claims full.
(define-type report (sumof (ok int) (failed string)))
(define c (icell int @c) (make-icell))
(define order (icell int @c) (make-icell))
(define total (icell int @c) (make-icell))
(define counter (addr int @p)
  (spawn (box int r) (let ((a (receive box))) (icell-put! order (+ (* 10 a) (receive box))))))
(define collector (addr report @p)
  (spawn (box report r)
    (tagcase (receive box)
      (ok v (icell-put! total v))
      (failed m (icell-put! total (if (string=? m "an i-cell written twice") 1000 500))))))
(define* failed (subr pure (string) report) (lambda (m) (sum failed m)))
(define* waiter (subr (maxeff (alloc @w) (await @c) (send @p) spin nondet) (int) (addr int @w))
  (lambda (k)
    (spawn (box int r) (begin (receive box) (send counter (+ k (icell-get c)))))))
(define w1 (addr int @w) (waiter 1))
(define w2 (addr int @w) (waiter 2))
(send w1 0)
(send w2 0)
(icell-put! c 1)
(define second (addr int @w)
  (spawn-monitored collector failed (box int r) (begin (receive box) (icell-put! c 2) (send collector (sum ok 0)))))
(send second 0)
(flush)
(+ (icell-get total) (+ (* 10 (icell-get c)) (+ (icell-get order) (race 0 (- 0 23)))))
