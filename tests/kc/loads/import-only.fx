;; => (10 12)
;; An import of some of a file's macros and values (C608): `clamp` and
;; `scale`, the rest of the file not given.
(define lib (load-module "files/clamps.fx"))
(import-with-syntax lib (only clamp scale))
(define limit int 2)
(list (clamp 50) (scale (+ limit 2)))
