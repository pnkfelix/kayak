;; => (105 107)
;; A loaded file's `import-with-syntax` (C601), the file and the one it
;; imports in a directory of their own: its load read from its directory,
;; the macro used in it and given on, its `base` the imported file's.
(define u (load-module "loaded-file-imports/user.fx"))
(import-with-syntax u)
(define base int 1)
(list ((with u g) 5) (add-base 7))
