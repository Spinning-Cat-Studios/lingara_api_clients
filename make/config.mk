# Shared variables (ADR 29.9.26m D5).
#
# LANGS starts empty. Each make/<lang>.mk appends `LANGS += <lang>` and
# defines codegen-<lang>, check-codegen-<lang> and test-<lang>; the
# aggregates in make/quality.mk run over whatever has joined.

LANGS :=
HELP_SECTIONS :=

# The one Rust toolchain every lane builds and lints on, and every workflow
# installs (ADR 19.12.26d). A floating stable let a newer clippy turn a
# release red with no code change. Raise it here and in every workflow's
# `toolchain:` in one commit; check-toolchain-pins holds them equal. `:=`, not
# `?=`: cargo exports CARGO to the processes it runs, so an inherited value
# would silently unpin a make called under `cargo run`. Override on the
# command line (make CARGO=…) when you mean to.
RUST_TOOLCHAIN := 1.91.1
CARGO := cargo +$(RUST_TOOLCHAIN)

SPEC_DIR := spec
SPEC_VIEW_DIR := $(SPEC_DIR)/generator
