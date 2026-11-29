;; => (5 11 7)
;; A loaded file of no parameters with a macro of its own (C595): expanded
;; in the file's scope, the template's free `one` the file's item, a use's
;; binder `one` renamed; and a hidden macro the file uses as well.
(define u (load-module "loaded-file-own-macro-lib.fx"))
(list ((with u g) 4) ((with u h) 10) ((with u k) 3))
