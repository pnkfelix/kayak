;; => 511
;; A template's free name, `(with #%toplevel one)` as the expander writes
;; it, in two uses (C593): the second's inside a binder `one` of its own.
;; Each such `with` of its use's expansion (C557's number), so that the
;; checker's `toplevel-plain` of the first, where nothing binds `one`, is
;; not the second's too, which read the binder (520, not Fixpt's 511).
(define one int 1)
(define-syntax add-one (syntax-rules ((_ e) (+ e one))))
(define g (subr (read (globals one)) (int) int) (lambda (n) (add-one n)))
(define h (subr (read (globals one)) (int) int) (lambda (one) (add-one one)))
(+ (* 100 (g 4)) (h 10))
