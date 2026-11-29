;; => (1 2 2 1 2 1 1)
;; A module's values in the order it is laid out (C602): a loaded file's
;; module, `(module (include made--load--K))`, its modules' values too,
;; through a module parameter, a path and a local, read each value as
;; another's until its values were ordered as written (`exports-as-written`,
;; `opened`).
(define env ((load-module "included-order/e3.fx")))
(define u ((load-module "included-order/u3.fx") env))
(define e2 (load-module "included-order/l.fx"))
(append (with u one) (list (with (with env m-l) p) (let ((v (with env m-l))) (with v q)) (with (with env m-b) x) (let ((v e2)) (with v x))))
