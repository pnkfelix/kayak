;; A file of module parameters with a macro of its own (C593).
(module-parameters ((m-base (load-moduleof "loaded-file-macros-base.fx") #:unqualified)))
(define-syntax add-one (syntax-rules ((_ e) (+ e one))))
(define g (subr pure (int) int) (lambda (n) (add-one n)))
(define h (subr pure (int) int) (lambda (one) (add-one one)))
