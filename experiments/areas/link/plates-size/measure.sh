#!/bin/sh
# Builds Plates in release as committed, then with iroh linked in, first with iroh's default
# features and then with only tls-ring, and prints the four binaries' sizes, unstripped and
# stripped. Run from the repository's root on macOS; it works in a temporary folder and leaves
# the repository and its target/ alone. Takes about 15 minutes on a cold build.
set -e
REPO=$(pwd)
HERE=$REPO/experiments/areas/link/plates-size
W=$(mktemp -d)
export CARGO_TARGET_DIR=$W/target
mkdir -p $W/ws
git archive HEAD Cargo.toml Cargo.lock src | tar -x -C $W/ws
cd $W/ws
cargo build --release -p plates -q
cp $CARGO_TARGET_DIR/release/plates $W/plates-base
cd src/plates
cargo add iroh@1.5.0 iroh-mdns-address-lookup@0.6.1 iroh-tickets@1.0.0 -q
cargo add tokio@1 --features rt-multi-thread -q
cp $HERE/iroh_size.rs src/iroh_size.rs
# Calls the probe from main behind an environment variable, so the linker keeps it.
perl -0pi -e 's/fn main\(\) -> ExitCode \{\n/mod iroh_size;\n\nfn main() -> ExitCode {\n    if std::env::var_os("PLATES_IROH_SIZE").is_some() {\n        iroh_size::run();\n    }\n/' src/main.rs
cd $W/ws
cargo build --release -p plates -q
cp $CARGO_TARGET_DIR/release/plates $W/plates-iroh
cd src/plates
sed -i '' 's/^iroh = "1.5.0"$/iroh = { version = "1.5.0", default-features = false, features = ["tls-ring"] }/' Cargo.toml
cd $W/ws
cargo build --release -p plates -q
cp $CARGO_TARGET_DIR/release/plates $W/plates-iroh-lean
for b in plates-base plates-iroh plates-iroh-lean; do strip -o $W/$b.stripped $W/$b; done
cd $W && ls -l plates-base plates-base.stripped plates-iroh plates-iroh.stripped plates-iroh-lean plates-iroh-lean.stripped | awk '{print $5, $9}'
