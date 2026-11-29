;; => 511
;; A loaded file of module parameters that defines a macro and uses it
;; (C593, Fixpt's `modules/own-macros-params.fx` as kayak's own): the
;; engine expands the file first, its template's free `one` written
;; `(with #%toplevel one)`, the file's top level's (its parameter's), even
;; inside a binder `one` of the use's.
(define b (load-module "loaded-file-macros-base.fx"))
(define u ((load-module "loaded-file-macros-lib.fx") b))
(import u g h)
(+ (* 100 (g 4)) (h 10))
