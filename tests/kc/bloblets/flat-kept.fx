;; => (5 7 4 3 9)
;; Flat arrays and flat sums across collections (§63 step 6a.3): a flat
;; array of `i32`s and a bloblet whose suffix holds a flat sum, whose labels
;; are its fields, moved by the collections a list's making forces; each
;; read after, the sum's tag through the moved owner's fields.
(define-type o (bloblet (fields symbol symbol) @b))
(define b o (make-bloblet 16 'p 'qqqq))
(define s (blobref o (sumof (p f64) (qqqq i32))) (blobref-at b 0))
(define a (flatarrayof i32 @h) (make-flatarray (i32-flat) 3 (int->i32 9)))
(define-rec
  (churn (subr (maxeff (alloc @l) spin (read @l) (read (globals churn))) (int (listof int @l)) int)
    (lambda (n acc) (if (= n 0) (list-length acc) (churn (- n 1) (cons n acc))))))
(blobref-set! (blobref-variant! s 'p) 2.5)
(churn 2000 nil)
(define x f64 (tagcase s (p v (blobref-get v)) (qqqq v 0.)))
(blobref-set! (blobref-variant! s 'qqqq) (int->i32 7))
(flatarray-set! a 0 (int->i32 3))
(churn 2000 nil)
(list (f64->int (f64* 2. x)) (tagcase s (p v -1) (qqqq v (i32->int (blobref-get v))))
      (string-length (symbol->string (bloblet-ref b 1))) (i32->int (flatarray-ref a 0)) (i32->int (flatarray-ref a 2)))
