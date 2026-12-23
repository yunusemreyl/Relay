.PHONY: build release test run install clean

build:
	cargo build --workspace

release:
	cargo build --release --workspace

test:
	cargo test --workspace

run:
	cargo run -p relay

install:
	./scripts/install.sh

clean:
	cargo clean
