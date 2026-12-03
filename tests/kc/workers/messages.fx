;; => 500500
;; K8 step 3.4: messages between processes placed on other workers. A
;; counter takes a thousand numbers, each sent by a feeder with an I-cell
;; it waits on for the answer before sending the next, so each round
;; crosses between them both ways; then the counter sleeps till a
;; deadline, on its worker, and fills the total its spawner waits for. A
;; send is put in its worker's outbox, which the next flush promotes and
;; delivers.
(define-type ask (sumof (number (productof (#:k int) (#:done (icell int @c))))))
(define total (icell int @c) (make-icell))
(define* counted
  (poly ((p place)) (subr (maxeff (receive p) (init @c) (io clock) nondet spin) ((inbox ask p) int int) unit))
  (plambda ((p place))
    (lambda (box k acc)
      (if (= k 0)
          (begin (sleep-until (i64+ (clock) (int->i64 2000000))) (icell-put! total acc))
          (tagcase (receive box)
            (number m (begin (icell-put! (extract m #:done) 0) ((proj counted p) box (- k 1) (+ acc (extract m #:k))))))))))
(define counter (addr ask @w) (spawn (box ask p) ((proj counted p) box 1000 0)))
(define* fed (subr (maxeff (send @w) (alloc @c) (await @c) nondet spin) (int) unit)
  (lambda (k)
    (if (> k 1000)
        #u
        (let ((done (the (icell int @c) (make-icell))))
          (begin (send counter (sum number (product (#:k k) (#:done done))))
                 (icell-get done)
                 (fed (+ k 1)))))))
(define feeder (addr int @w) (spawn (box int p) (fed 1)))
(icell-get total)
