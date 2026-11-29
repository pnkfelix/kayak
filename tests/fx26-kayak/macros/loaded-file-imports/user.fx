;; A module file importing the macros of a file beside it (C601).
(define lib (load-module "lib.fx"))
(import-with-syntax lib)
(define g (lambda ((n int)) (add-base n)))
