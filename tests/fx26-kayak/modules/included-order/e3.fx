;; A module of two modules, a load and an instance (C602).
(module-parameters ())
(define m-b (load-module "l.fx"))
(define m-l ((load-module "ll.fx") m-b))
