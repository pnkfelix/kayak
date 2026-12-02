;; => 10605200
;; Writes into I-cells moved into the shared space (K8 step 1d1): each
;; turn a list made young is put into a cell of its own, then a list made
;; long before (old by now) into another, and a list holding both; the
;; collections that follow move what each reaches (young at once, through
;; the old one's objects too) and leave the cells' claims full; every tenth
;; turn a `flush`, which forces them (K8 step 1d3). Each cell
;; read back, its lists summed. scripts/gc-stress.sh runs it built with a
;; collection at every allocation, so that cycles finish and move what the
;; writes reach of old objects (K8 step 1d2), and in process every 997 (a
;; program of I-cells reads the scheduler's items); the verifier checking
;; that no shared slot points into the worker's heap unbuffered, and that
;; no slot is left pointing at an object moved.
(define* upto (subr (maxeff (alloc @c) spin) (int (listof int)) (listof int))
  (lambda (n acc)
    (if (= n 0) acc (upto (- n 1) (cons n acc)))))
(define* added (subr spin ((listof int) int) int)
  (lambda (l acc)
    (if (null? l) acc (added (cdr l) (+ acc (car l))))))
(define old (listof int) (upto 100 nil))
(define* turns (subr (maxeff (alloc @c) (init @c) (await @c) flush spin) (int int) int)
  (lambda (i acc)
    (if (= i 0)
        acc
        (let ((young (upto i nil))
              (a (the (icell (listof int) @c) (make-icell)))
              (b (the (icell (listof int) @c) (make-icell)))
              (both (the (icell (listof (listof int)) @c) (make-icell))))
          (begin
            (icell-put! a young)
            (icell-put! b old)
            (icell-put! both (cons young (cons old nil)))
            (upto 50 nil)
            (if (= 0 (remainder i 10)) (flush) #u)
            (turns (- i 1)
                   (+ acc
                      (+ (added (icell-get a) 0)
                         (+ (added (icell-get b) 0)
                            (added (car (icell-get both)) 0))))))))))
(turns 300 0)
