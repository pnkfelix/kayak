;; => (#t #t #t #t #t #t #t #t #t #t)
;; A literal is one object each time it is evaluated, as Fixpt makes it
;; once (`docs/fx26.md`: a `#u8` and a `#utf8` "made once and interned", a
;; quote interned, equal quotes one on every machine). kc made a
;; bytevector, a `utf8`, a vector and a quoted list holding one anew at each
;; evaluation (C622, C625), so `(eq? (f) (f))` was `#f`; now each is data
;; of the image, a quote's interned by its fingerprint (C821). Kept through
;; collections: a heap list holding them. Two literals of the same bytes,
;; one object or not, unspecified, not tested (Fixpt's `fx-ast-eval` keeps
;; two `utf8`s of one text apart, so two equal quotes holding them too);
;; equal quotes else are. And a string in a quote in a procedure, which a
;; built program could not link.
(define-type d datum)
(define* fb (subr pure () bytevector) (lambda () #u8(1 2 3)))
(define* fu (subr pure () utf8) (lambda () #utf8"abc"))
(define* fs (subr pure () string) (lambda () "abc"))
(define* fl (subr pure () d) (lambda () '(1 2 3)))
(define* fq (subr pure () d) (lambda () '(1 #u8(4) "x")))
(define* fv (subr pure () d) (lambda () '#(1 #u8(7) "s")))
(define* fv2 (subr pure () d) (lambda () '#(1 #u8(7) "s")))
(define* fq2 (subr pure () d) (lambda () '(1 #u8(4) "x")))
(define* fstr (subr pure () d) (lambda () '(1 "s")))
(define* garbage (subr (maxeff (alloc @heap) spin) (int (listof d @heap)) (listof d @heap))
  (lambda (n acc) (if (= n 0) acc (garbage (- n 1) (cons (fv) (cons (list n) acc))))))
(define kept (listof d @heap) (garbage 2000 nil))
(list (eq? (fb) (fb)) (eq? (fu) (fu)) (eq? (fs) (fs)) (eq? (fl) (fl)) (eq? (fq) (fq)) (eq? (fv) (fv))
      (eq? (fv) (fv2)) (eq? (fq) (fq2)) (eq? (car kept) (fv)) (pair? (fstr)))
