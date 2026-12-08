(require 'package)
(setq package-archives
      '(("gnu" . "https://elpa.gnu.org/packages/")
        ("melpa" . "https://melpa.org/packages/")))
(package-initialize)
(unless (require 'ox-rst nil t)
  (package-refresh-contents)
  (package-install 'ox-rst)
  (require 'ox-rst))

(require 'ox-publish)

(let* ((org-dir (or (getenv "DSEAMS_ORG_DIR") "./orgmode"))
       (out-dir (or (getenv "DSEAMS_RST_DIR") "./_build/rst")))
  (setq org-publish-project-alist
        `(("dseams-rs-org"
           :base-directory ,org-dir
           :base-extension "org"
           :exclude "^contributing/"
           :publishing-directory ,out-dir
           :publishing-function org-rst-publish-to-rst
           :recursive t
           :headline-levels 4
           :with-author nil
           :with-toc nil
           :section-numbers nil)))
  (org-publish "dseams-rs-org" t))
