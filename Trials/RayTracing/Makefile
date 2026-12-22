BIN := build/probe

.PHONY: all compare
all: $(BIN)

$(BIN): Engine/*.rs ../../Engine/math.rs Cargo.toml Cargo.lock Makefile
	cargo build --release --locked --target-dir build/cargo
	cp build/cargo/release/probe $@

compare: $(BIN)
	python3 compare.py
