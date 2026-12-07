;; => 9
;; `bloblet-freeze` freezes the fields alone (C746, Fixpt's lowering): a
;; byte may still be set.
(define b (bloblet (fields int) @b) (make-bloblet 1 1))
(bloblet-freeze b)
(bloblet-set-byte! b 0 8)
(+ (bloblet-byte b 0) (bloblet-ref b 0))
