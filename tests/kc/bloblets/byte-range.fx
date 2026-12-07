;; => ! bloblet byte: out of range
;; A byte past the suffix (C746).
(define b (bloblet (fields) @b) (make-bloblet 2))
(bloblet-byte b 2)
