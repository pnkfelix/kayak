;; A loaded file whose macros are its own (C595).
(define one int 1)
(define-syntax add-one (syntax-rules ((_ e) (+ e one))))
(hide (define-syntax add-four (syntax-rules ((_ e) (+ e 4)))))
(define g (subr pure (int) int) (lambda (n) (add-one n)))
(define h (subr pure (int) int) (lambda (one) (add-one one)))
(define k (subr pure (int) int) (lambda (n) (add-four n)))
