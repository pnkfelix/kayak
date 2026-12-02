;; => 42
;; An I-cell of transmissible values (`int`, a binder of kind `sendable`)
;; filled by another process, and one of a reference, which can be written:
;; what is got back is the reference put, written through and `eq?` to it
;; (K8, docs/research/k8-threads.md: a write moves its value, it does not
;; copy it, so identity is kept; C633's choice by type, reverted).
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
(define r (ref int @h) (new 1))
(define local (icell (ref int @h) @l) (make-icell))
(icell-put! local r)
(set (icell-get local) 2)
(+ (icell-get c) (if (eq? (icell-get local) r) (get r) 0))
