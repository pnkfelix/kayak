;; => (1 2 3)
;; `make-bloblet`'s operands made in order, then the object (C746): each
;; field's effect before the next's.
(define seen (ref (listof int @l) @r) (new nil))
(define note (subr (maxeff (read @r) (write @r) (alloc @l) (read (globals seen))) (int) int)
  (lambda (x) (begin (set seen (cons x (get seen))) x)))
(define b (bloblet (fields int int) @b) (make-bloblet (note 1) (note 2) (note 3)))
(reverse (get seen))
