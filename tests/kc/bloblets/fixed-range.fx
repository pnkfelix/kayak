;; => 88
;; `int->T` wraps any integer (C747, Fixpt's `fixed_op`): 300 a `u8` of
;; 44, and its sum with itself 88.
(define x u8 (int->u8 300))
(u8->int (u8+ x x))
