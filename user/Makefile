.PHONY: all build clean

all: build

build:
	@# Rename _cargo to .cargo for build
	@if [ -d "_cargo" ]; then mv _cargo .cargo; fi
	cargo build --release
	@# Rename back
	@if [ -d ".cargo" ]; then mv .cargo _cargo; fi

clean:
	cargo clean
