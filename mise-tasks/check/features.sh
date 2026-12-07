#!/usr/bin/env bash
#MISE description="Each crate compiles warning-free with no features and with each feature alone"
#MISE env={CARGO_TARGET_DIR = "target/features"}
# verify depends on check:features. A starter: the template writes this file
# once and never rewrites it, so the repository keeps its own feature sets
# here. A feature added to a crate is added to its list here by hand.
#
# A warning fails the check: an item compiled by more feature sets than use
# it is unused in some set, and only that set shows it. cargo check takes no
# rustc arguments after --, so the denial goes through RUSTFLAGS.
set -euo pipefail
export RUSTFLAGS="${RUSTFLAGS:+${RUSTFLAGS} }-D warnings"

# Checks a crate with no features, then with each named feature alone.
alone() {
  local package="$1"
  shift
  cargo check --locked --package "${package}" --all-targets \
    --no-default-features
  local feature
  for feature in "$@"; do
    cargo check --locked --package "${package}" --all-targets \
      --no-default-features --features "${feature}"
  done
}

alone shrub-parser arbitrary debug-tracing diagnostics serde winnow-parser
alone shrub-core experimental-parser serde
alone shrub-process
alone shrub-interactive basic completion highlighting minimal reedline vt
alone shrub-test-harness insta
alone shrub-experimental-builtins \
  builtin.cat builtin.head builtin.ls builtin.save builtin.tail builtin.tree
alone shrub-builtins \
  builtin.alias builtin.bg builtin.bind builtin.break builtin.builtin \
  builtin.caller builtin.cd builtin.colon builtin.command builtin.compgen \
  builtin.complete builtin.compopt builtin.continue builtin.declare \
  builtin.dirs builtin.dot builtin.echo builtin.enable builtin.eval \
  builtin.exec builtin.exit builtin.export builtin.false builtin.fc builtin.fg \
  builtin.getopts builtin.hash builtin.help builtin.history builtin.jobs \
  builtin.kill builtin.let builtin.mapfile builtin.popd builtin.printf \
  builtin.pushd builtin.pwd builtin.read builtin.return builtin.set \
  builtin.shift builtin.shopt builtin.suspend builtin.test builtin.times \
  builtin.trap builtin.true builtin.type builtin.ulimit builtin.umask \
  builtin.unalias builtin.unset builtin.wait
alone shrub-coreutils-builtins \
  coreutils.all coreutils.arch coreutils.b2sum coreutils.base32 \
  coreutils.base64 coreutils.basename coreutils.basenc coreutils.cat \
  coreutils.cksum coreutils.comm coreutils.cp coreutils.csplit coreutils.cut \
  coreutils.date coreutils.dd coreutils.df coreutils.dir coreutils.dircolors \
  coreutils.dirname coreutils.du coreutils.echo coreutils.env coreutils.expand \
  coreutils.expr coreutils.factor coreutils.false coreutils.fmt coreutils.fold \
  coreutils.head coreutils.hostname coreutils.join coreutils.link coreutils.ln \
  coreutils.ls coreutils.md5sum coreutils.mkdir coreutils.mktemp \
  coreutils.more coreutils.mv coreutils.nl coreutils.nproc coreutils.numfmt \
  coreutils.od coreutils.paste coreutils.pr coreutils.printenv \
  coreutils.printf coreutils.ptx coreutils.pwd coreutils.readlink \
  coreutils.realpath coreutils.rm coreutils.rmdir coreutils.seq \
  coreutils.sha1sum coreutils.sha224sum coreutils.sha256sum \
  coreutils.sha384sum coreutils.sha512sum coreutils.shred coreutils.shuf \
  coreutils.sleep coreutils.sort coreutils.split coreutils.sum coreutils.sync \
  coreutils.tac coreutils.tail coreutils.tee coreutils.test coreutils.touch \
  coreutils.tr coreutils.true coreutils.truncate coreutils.tsort \
  coreutils.uname coreutils.unexpand coreutils.uniq coreutils.unlink \
  coreutils.vdir coreutils.wc coreutils.whoami coreutils.yes

# shrub-shell and shrub refuse to compile without an input backend, so every
# set of theirs that names no backend carries `minimal`.
for features in \
  minimal basic vt reedline minimal,schema minimal,experimental-builtins \
  minimal,experimental-bundled-coreutils minimal,experimental-load \
  minimal,experimental-parser minimal,experimental; do
  cargo check --locked --package shrub-shell --all-targets \
    --no-default-features --features "${features}"
done
for features in \
  minimal basic vt reedline minimal,experimental-builtins \
  minimal,experimental-bundled-coreutils minimal,experimental-load \
  minimal,experimental-parser minimal,experimental; do
  cargo check --locked --package shrub --all-targets \
    --no-default-features --features "${features}"
done
