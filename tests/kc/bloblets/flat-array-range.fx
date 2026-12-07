;; => ! flatarray: index out of range
;; A flat array's element past its length (§63 step 6a.3).
(define a (flatarrayof f64 @h) (make-flatarray (f64-flat) 3 0.))
(flatarray-ref a 3)
