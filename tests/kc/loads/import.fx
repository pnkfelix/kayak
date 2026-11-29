;; => 2099
;; A program's `import-with-syntax` (C608): the file's macros, each
;; expanded as the file means it (its `limit`, its hidden `twice`), each
;; use a query of its own, given what the import reads of the file
;; (`file-macros`), which an edit of a body there leaves as it was. (No
;; top-level `limit` here: kc redefines no global an `include` gave, not
;; yet, TODO §51.)
(define lib (load-module "files/clamps.fx"))
(import-with-syntax lib)
(let ((limit 99)) (+ (* 100 (clamp2 (+ limit 1))) limit))
