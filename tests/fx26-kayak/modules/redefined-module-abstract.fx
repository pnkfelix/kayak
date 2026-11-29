;; => 5
;; A module of an abstract type defined at the top level again (C602):
;; Fixpt checks the uses again, 5; the engine gave the new `value` the old
;; `zero`, 0, until it refused the module defined again.
(define mid (module (define-generative t int #:seal up #:unseal down) (define zero t (up 0)) (define value (subr pure (t) int) (lambda (c) (down c)))))
(define one (with mid zero))
(define use (lambda () ((with mid value) one)))
(define mid (module (define-generative t string #:seal up #:unseal down) (define zero t (up "hello")) (define value (subr pure (t) int) (lambda (c) (string-length (down c))))))
(use)
