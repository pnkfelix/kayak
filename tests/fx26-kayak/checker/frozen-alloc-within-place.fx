;;; Consing onto data frozen into a place, in a procedure whose effect says
;;; only that it allocates in the place: making data frozen into a place is
;;; the place's allocation, `(alloc (acyclic p))` within `(alloc p)`
;;; (Fixpt's `Effect::within`, Kayak's 2026-10-28), which kayak's checker
;;; refused (C783).
(define push (poly ((p place)) (subr (alloc p) ((listof int (acyclic p))) (listof int (acyclic p))))
  (plambda ((p place)) (lambda (xs) (the (listof int (acyclic p)) (cons 1 xs)))))
(letrena a (car ((proj push a) (the (listof int (acyclic a)) (rcons a 2 nil)))))
