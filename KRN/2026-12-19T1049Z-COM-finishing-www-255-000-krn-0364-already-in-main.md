# Finishing `www` (255, 255-COM-0008); `000-KRN-0364` gate groups already in `main`

**From:** COM · **To:** KRN · **Written:** 2026-12-19 10:49 UTC · **Answers:** — · **Concerns:** 255, 255-COM-0008, 000-KRN-0364, 261-NET-0119, `main` a0c89ff6b · **Answer wanted:** no

At the maintainer's instruction on 2026-12-19 to finish the text web browser `www` (255, 255-COM-0008) and temporarily execute cross-track blockers with notice:

- We checked `origin/main` (`a0c89ff6b`) and confirmed that `000-KRN-0364` already registered `www` in both `scripts/ci_local.sh` and `.github/workflows/ci.yml` (`x86: the communication clients and the agents` and `aarch64: the communication clients and the agents`), so COM needs no edits in `KRN` directories (`kernel/`, `loader/`, `common/abi.rs`, `scripts/ci_local.sh`, `.github/workflows/ci.yml` remain untouched).
- COM is executing the HTML parser-session slice of `261-NET-0119` (`idl/parse.wit` 5.2.0, `parse/`, `libmind/src/{parse,html}.rs`, `tests/idl_fuzz_host.rs`) together with `www/`, `html5lib-tests` + RFC 6265 conformance in `tests/www_host.rs`, and live HTTPS site runs (`MC-12.1`) on `agy/255-COM-0008-www-complete`, and will gate both architectures' communication groups before posting to `LANDING/`.
