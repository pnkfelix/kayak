;; A macro whose template names this file's `base` (C601).
(define base int 100)
(define-syntax add-base (syntax-rules ((_ e) (+ e base))))
