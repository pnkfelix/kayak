;; => 7003492
;; Writes of large objects into I-cells (K8): a string made long before
;; (old by now) and one made each turn, both past a page's quarter, put
;; into cells, and a list made young into a third. A large object is
;; never copied: the collection that follows moves it into the shared
;; space in place. Every tenth turn a `flush`, which forces them. Each
;; cell read back. An I-cell holds only what may cross into a process
;; (Fixpt's 89c267c0), so no array: the worker's large array beside them,
;; given a young list each turn, is the barrier's alone. scripts/gc-stress.sh
;; runs it built with a collection at every allocation, the verifier
;; checking that no shared slot points into the worker's heap unbuffered.
(define* upto (subr (maxeff (alloc @c) spin) (int (listof int)) (listof int))
  (lambda (n acc)
    (if (= n 0) acc (upto (- n 1) (cons n acc)))))
(define* added (subr spin ((listof int) int) int)
  (lambda (l acc)
    (if (null? l) acc (added (cdr l) (+ acc (car l))))))
(define* doubled (subr spin (string int) string)
  (lambda (s n) (if (= n 0) s (doubled (string-append s s) (- n 1)))))
(define old (listof int) (upto 100 nil))
(define big (arrayof (listof int) @c) (make-array 2000 old))
(define base string (doubled "abcd" 10))
(define* turns (subr (maxeff (alloc @c) (init @c) (await @c) (read @c) (write @c) flush spin) (int int) int)
  (lambda (i acc)
    (if (= i 0)
        acc
        (let ((young (upto i nil))
              (fresh (string-append base (int->string i)))
              (a (the (icell string @c) (make-icell)))
              (b (the (icell string @c) (make-icell)))
              (c (the (icell (listof int) @c) (make-icell))))
          (begin
            (array-set! big (remainder i 2000) young)
            (icell-put! a base)
            (icell-put! b fresh)
            (icell-put! c young)
            (upto 50 nil)
            (if (= 0 (remainder i 10)) (flush) #u)
            (turns (- i 1)
                   (+ acc
                      (+ (string-length (icell-get a))
                         (+ (string-length (icell-get b))
                            (+ (added (icell-get c) 0)
                               (- (added (array-ref big (remainder i 2000)) 0)
                                  (added young 0))))))))))))
(turns 300 0)
