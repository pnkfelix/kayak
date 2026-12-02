;; => 18
;; A word's entry guard that fails (C634): `run` is compiled with `f`'s body
;; in line, guarded on `f`'s being written once, and that fast version calls
;; a primitive, so it has a `save` of its own; `f` written again, the guard
;; fails, before any `save`, to the slow version's. Tier 5 compiled the
;; slow `save` as if the fast one's had run, so under `--fixpt-calls` it left
;; the link on the machine stack and the word returned one word off (found
;; by Fixpt's `modules/inline-members.fx`, at 3d3fb596).
(define f (subr pure (int) int) (lambda (l) (bitwise-xor l 1)))
(define g (subr pure (int) int) (lambda (l) (+ l 1)))
(define run (subr (maxeff spin (read @globals)) (int int) int)
  (lambda (i l) (if (= i 10) l (run (+ i 1) (f l)))))
(define f g)
(run 0 8)
