;; => ! suffix ref: the bloblet's suffix has no byte 8
;; `blobref+` past the suffix (C747).
(define-type o (bloblet (fields) @b))
(define b o (make-bloblet 8))
(define r (blobref o i32) (blobref-at b 0))
(define q (blobref o i32) (blobref+ r 8))
