;; Two instances of one file of module parameters, the same arguments
;; (C603): Fixpt makes two, their abstract types two, and refuses the one's
;; value given the other's procedure; the engine shared one module, and
;; accepted it, until it refused the second instance.
(define a ((load-module "instance-twice/base.fx")))
(define b ((load-module "instance-twice/base.fx")))
((with b value) (with a zero))
