;; => 42
;; An I-cell of transmissible values (`int`, a binder of kind `sendable`)
;; filled by another process, and one its process keeps, of a list. An
;; I-cell holds only what may cross into a process whether or not it ever
;; does (Fixpt's 89c267c0, kayak's docs/requests/fixpt-icell-sendable.md):
;; one of a reference, which this test filled before, is refused now
;; (Fixpt's processes/icell-array.fx).
(define-type (req (m type)) (productof (v m) (reply (icell m @r))))
(define* make-echo
  (poly ((m sendable))
    (subr (maxeff (alloc @e) (init @r) nondet spin) () (addr (req m) @e)))
  (plambda ((m sendable))
    (lambda ()
      (spawn (box (req m) p)
        (letrec ((go (subr (maxeff (receive p) (init @r) nondet spin) () unit)
                   (lambda () (begin (let ((q (receive box))) (icell-put! (extract q reply) (extract q v))) (go)))))
          (go))))))
(define echo (addr (req int) @e) ((proj make-echo int)))
(define c (icell int @r) (make-icell))
(send echo (product (v 40) (reply c)))
(define local (icell (listof int) @l) (make-icell))
(icell-put! local (list 1 1))
(+ (icell-get c) (+ (car (icell-get local)) (car (cdr (icell-get local)))))
