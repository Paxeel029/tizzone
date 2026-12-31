# shell
when: bash, shell, terminal, command, linux, systemd, terminale, comando

- `set -euo pipefail`; variables always quoted; `mktemp` for temporary files. Check with `bash -n`.
- Commands here run isolated: they see only the working folder, not the system. Anything about the system goes in a script or an explanation, and say so. Do not assume the distribution: ask or handle more than one package manager.
- Before deleting or overwriting show what will be touched. Never `rm -rf` with variables that may be empty.
- Names with spaces: `find -print0 | xargs -0`, or loops over `*`.
