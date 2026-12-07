;; => ! bloblet field: the bloblet's fields are frozen
;; A field set after `bloblet-freeze` (C746): Fixpt's failure.
(define b (bloblet (fields int) @b) (make-bloblet 0 1))
(bloblet-freeze b)
(bloblet-set! b 0 2)
