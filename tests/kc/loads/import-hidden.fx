;; => 10
;; An import of a file's macros in a `hide` (Fixpt's
;; `module-files/phase1-uses-empty.fx`): kc gave its expansion the files
;; the program loads only where the form itself was the import, so the
;; file was not found ("cannot read").
(hide (define lib (load-module "files/clamps.fx"))
      (import-with-syntax lib (only clamp)))
(clamp 50)
