;; => 45000
;; Arrays past a page's quarter made in a page (kc's code bumps in line:
;; an object fits its page's room however large), kept through
;; collections: a copying one copies each into a large object of its own,
;; which it keeps (it reached it as it made it). scripts/gc-stress.sh runs
;; it built under each major collector, `copy` the one that freed them.
(define* arrays (subr (maxeff (alloc @x) spin) (int (listof (arrayof int @x))) (listof (arrayof int @x)))
  (lambda (n acc)
    (if (= n 0) acc (arrays (- n 1) (cons (make-array 1500 n) acc)))))
(define* upto (subr (maxeff (alloc @x) spin) (int (listof int)) (listof int))
  (lambda (n acc)
    (if (= n 0) acc (upto (- n 1) (cons n acc)))))
(define* total (subr (maxeff (read @x) spin) ((listof (arrayof int @x)) int) int)
  (lambda (l s)
    (if (null? l) s (total (cdr l) (+ s (+ (array-ref (car l) 0) (array-ref (car l) 1499)))))))
(define* churn (subr (maxeff (alloc @x) (read @x) spin) (int (listof (arrayof int @x)) int) int)
  (lambda (k l s)
    (if (= k 0)
        s
        (let ((more (arrays 5 nil)))
          (begin
            (upto 300 nil)
            (churn (- k 1) l (+ s (+ (total l 0) (total more 0)))))))))
(churn 100 (arrays 20 nil) 0)
