;; => 500500
;; K8 step 3's second program of workers: a process placed on another
;; worker fills I-cells its spawner waits on, one with a number and one
;; with a list made on that worker's heap. The fill claims each cell for
;; that worker; its flush, before it idles, moves the list into the shared
;; space and makes the cells full, and tells the first worker, whose main
;; task, nothing else to run, waits for that (no barrier at a form's end:
;; what a placed process does may come after it).
(define* upto (subr (maxeff (alloc @c) spin) (int (listof int)) (listof int))
  (lambda (n acc)
    (if (= n 0) acc (upto (- n 1) (cons n acc)))))
(define* added (subr spin ((listof int) int) int)
  (lambda (l acc)
    (if (null? l) acc (added (cdr l) (+ acc (car l))))))
(define n (icell int @r) (make-icell))
(define l (icell (listof int) @r) (make-icell))
(define w (addr unit @w)
  (spawn (box unit p) (begin (icell-put! n 1000) (icell-put! l (upto 1000 nil)))))
(if (= (icell-get n) (length (icell-get l))) (added (icell-get l) 0) -1)
