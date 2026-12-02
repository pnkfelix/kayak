;; => 10605200
;; Writes of large objects into I-cells (K8): an array made long before
;; (old by now) and one made each turn, both past a page's quarter, put
;; into cells; each given a list made young. A large object is never
;; copied: the collection that follows moves it into the shared space in
;; place, and what it holds of the worker's as any shared object's (young
;; at once, old at a cycle's finish); every tenth turn a `flush`, which
;; forces them. Each cell read back, its lists summed. scripts/gc-stress.sh
;; runs it built with a collection at every allocation, the verifier
;; checking that no shared slot, a large object's too, points into the
;; worker's heap unbuffered.
(define* upto (subr (maxeff (alloc @c) spin) (int (listof int)) (listof int))
  (lambda (n acc)
    (if (= n 0) acc (upto (- n 1) (cons n acc)))))
(define* added (subr spin ((listof int) int) int)
  (lambda (l acc)
    (if (null? l) acc (added (cdr l) (+ acc (car l))))))
(define old (listof int) (upto 100 nil))
(define big (arrayof (listof int) @c) (make-array 2000 old))
(define* turns (subr (maxeff (alloc @c) (init @c) (await @c) (read @c) (write @c) flush spin) (int int) int)
  (lambda (i acc)
    (if (= i 0)
        acc
        (let ((young (upto i nil))
              (fresh (the (arrayof (listof int) @c) (make-array 1500 old)))
              (a (the (icell (arrayof (listof int) @c) @c) (make-icell)))
              (b (the (icell (arrayof (listof int) @c) @c) (make-icell))))
          (begin
            (array-set! big (remainder i 2000) young)
            (array-set! fresh 7 young)
            (icell-put! a big)
            (icell-put! b fresh)
            (upto 50 nil)
            (if (= 0 (remainder i 10)) (flush) #u)
            (turns (- i 1)
                   (+ acc
                      (+ (added (array-ref (icell-get a) (remainder i 2000)) 0)
                         (+ (added (array-ref (icell-get b) 7) 0)
                            (added (array-ref (icell-get b) 8) 0))))))))))
(turns 300 0)
