;; => 4950
;; Bloblets holding lists, made and set many times (C746): their fields
;; through the barrier and the collector, at a heap of a few words too.
(define-rec
  (total (subr (maxeff (read @l) spin (read (globals total))) ((listof int @l) int) int)
    (lambda (xs acc) (if (null? xs) acc (total (cdr xs) (+ acc (car xs)))))))
(define b (bloblet (fields (listof int @l)) @b) (make-bloblet 8 nil))
(define-rec
  (go (subr (maxeff (alloc @l) (alloc @b) (read @b) (write @b) spin (read (globals b go))) (int) int)
    (lambda (i) (if (= i 100) 0 (begin (bloblet-set! b 0 (cons i (bloblet-ref b 0))) (make-bloblet 16 (bloblet-ref b 0)) (go (+ i 1)))))))
(go 0)
(total (bloblet-ref b 0) 0)
