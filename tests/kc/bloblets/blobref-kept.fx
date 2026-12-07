;; => (77 99 8 7)
;; Blobrefs across collections (C747): one in a frame's variable and one
;; in a ref cell (through the barrier, tag 010), their owner moved by
;; the collections a list's making forces; each written and read after.
(define-type o (bloblet (fields int) @b))
(define b o (make-bloblet 32 7))
(define cell (ref (blobref o i64) @c) (new (blobref-at b 8)))
(define-rec
  (churn (subr (maxeff (alloc @l) spin (read @l) (read (globals churn))) (int (listof int @l)) int)
    (lambda (n acc) (if (= n 0) (list-length acc) (churn (- n 1) (cons n acc))))))
(define x (blobref o i64) (blobref-at b 16))
(churn 2000 nil)
(blobref-set! (get cell) (int->i64 77))
(churn 2000 nil)
(blobref-set! x (int->i64 99))
(churn 2000 nil)
(list (i64->int (blobref-get (get cell))) (i64->int (blobref-get x))
      (blobref-offset (get cell)) (bloblet-ref (blobref-owner x) 0))
