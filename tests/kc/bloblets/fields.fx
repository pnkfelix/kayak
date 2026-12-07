;; => (10 7 200 3)
;; A bloblet's fields and suffix (C746): made with two fields and three
;; bytes, one field set, a byte set, each read back.
(define b (bloblet (fields int int) @b) (make-bloblet 3 10 20))
(bloblet-set! b 1 7)
(bloblet-set-byte! b 2 200)
(list (bloblet-ref b 0) (bloblet-ref b 1) (bloblet-byte b 2) (bloblet-bytes b))
