;; The modules e3.fx gives, through its parameter: by paths, and bound to
;; locals and opened (C602).
(module-parameters ((env (load-moduleof "e3.fx") #:unqualified)))
(define one (list (with (with env m-l) p) (let ((v (with env m-l))) (with v q)) (let ((w env)) (with (with w m-b) y))))
