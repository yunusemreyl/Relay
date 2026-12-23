.PHONY: build release test run install uninstall clean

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

uninstall:
	./scripts/uninstall.sh

clean:
	cargo clean
