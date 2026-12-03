;; => 10100
;; K8 step 3's third program of workers: a process placed on another
;; worker waits for I-cells its spawner fills, and fills the ones its
;; spawner waits for, a hundred times by turns. Each side's waits are
;; woken by the other's flush: the placed one's while its worker is idle
;; (a worker with waiters looks at them again each time a worker makes
;; I-cells full), the first's while its main task waits.
(define* cells (subr (maxeff (alloc @c) (alloc @r) spin) (int (listof (icell int @r))) (listof (icell int @r)))
  (lambda (n acc)
    (if (= n 0) acc (cells (- n 1) (cons (make-icell) acc)))))
(define asks (listof (icell int @r)) (cells 100 nil))
(define answers (listof (icell int @r)) (cells 100 nil))
(define* answered (subr (maxeff (await @r) (init @r) spin) ((listof (icell int @r)) (listof (icell int @r))) unit)
  (lambda (as bs)
    (if (null? as)
        #u
        (begin
          (icell-put! (car bs) (* 2 (icell-get (car as))))
          (answered (cdr as) (cdr bs))))))
(define* asked (subr (maxeff (await @r) (init @r) spin) ((listof (icell int @r)) (listof (icell int @r)) int int) int)
  (lambda (as bs k acc)
    (if (null? as)
        acc
        (begin
          (icell-put! (car as) k)
          (asked (cdr as) (cdr bs) (+ k 1) (+ acc (icell-get (car bs))))))))
(define w (addr unit @w) (spawn (box unit p) (answered asks answers)))
(asked asks answers 1 0)
