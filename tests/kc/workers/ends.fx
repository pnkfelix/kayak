;; => 3
;; K8 step 3's first program of workers (Ghuloum's way, a step each): three
;; processes that only end, each placed on another worker in the test mode
;; (`KAYAK_PLACE=spread`; kc-steps runs it so at two workers, built and in
;; process), adopted and run there, on that worker's heap: the third makes
;; lists enough to be collected there, calling a global procedure. The
;; answer the first worker's alone, as at one worker.
(define* upto (subr (maxeff (alloc @c) spin) (int (listof int)) (listof int))
  (lambda (n acc)
    (if (= n 0) acc (upto (- n 1) (cons n acc)))))
(define* churn (subr (maxeff (alloc @c) spin) (int) unit)
  (lambda (k) (if (= k 0) #u (begin (upto 1000 nil) (churn (- k 1))))))
(define a (addr int @w) (spawn (box int p) #u))
(define b (addr unit @w) (spawn (box unit p) #u))
(define c (addr int @w) (spawn (box int p) (churn 200)))
3
