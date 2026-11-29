;; A module defined at the top level again, its item at another type
;; (C602): Fixpt refuses the use, broken; the engine ran it and read the
;; string as an int, until it refused the module defined again.
(define mid (module (define x int 1)))
(define use (lambda () (+ 1 (with mid x))))
(define mid (module (define x string "hello")))
(use)
