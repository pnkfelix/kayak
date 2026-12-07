;; => ! bloblet byte: not a byte
;; A byte of 256 (C746).
(define b (bloblet (fields) @b) (make-bloblet 2))
(bloblet-set-byte! b 0 256)
