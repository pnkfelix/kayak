;; A maker of a module of an abstract type (C603).
(module-parameters ())
(define-generative t int #:seal up #:unseal down)
(define zero t (up 0))
(define* value (subr pure (t) int) (lambda (x) (down x)))
