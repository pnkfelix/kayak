;; => 2001500500
;; Many I-cells and mailboxes made and dropped: a cell a turn, written and
;; read; a process a turn, its mailbox sent one number, its answer through
;; a cell of its own. Built, scripts/gc-stress.sh runs it with a collection
;; at every allocation (C638): its waits' stores, logged by the barrier as
;; a cycle marks, pointed to young objects a minor one then cleared, which
;; the next slice followed.
(define* turns (subr (maxeff (alloc @c) (init @c) (await @c) spin) (int int) int)
  (lambda (i acc)
    (if (= i 0)
        acc
        (let ((c (the (icell int @c) (make-icell))))
          (begin (icell-put! c i) (turns (- i 1) (+ acc (icell-get c))))))))
(define* asked (subr (maxeff (alloc @c) (alloc @w) (init @c) (await @c) (send @w) spin nondet) (int int) int)
  (lambda (i acc)
    (if (= i 0)
        acc
        (let ((c (the (icell int @c) (make-icell))))
          (let ((p (the (addr int @w) (spawn (box int r) (icell-put! c (receive box))))))
            (begin (send p i) (asked (- i 1) (+ acc (icell-get c)))))))))
(+ (turns 1000 0) (* 1000 (asked 2000 0)))
