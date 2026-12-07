;; => ! a bloblet's suffix is 0 to 4 GiB
;; A suffix of a negative size (C746).
(define n int (- 0 1))
(define b (bloblet (fields) @b) (make-bloblet n))
