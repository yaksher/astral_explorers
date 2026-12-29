APP := target/Astral Explorers.app
RUST_PIN := 1.95.0
HEADLESS := --frozen --no-default-features
REPORT := $(or $(CARGO_TARGET_DIR),target)/headless

.PHONY: app headless server
app:
	cargo build --release --locked
	mkdir -p "$(APP)/Contents/MacOS" "$(APP)/Contents/Resources"
	install -m 644 content/parts.toml "$(APP)/Contents/Resources/parts.toml"
	@if test -d content/art; then \
	  mkdir -p "$(APP)/Contents/Resources/art"; \
	  rm -f "$(APP)/Contents/Resources/art/visuals.toml"; \
	  find content/art -type f \( -name model.aem -o -name seams.toml -o -name '[0-9]*.rgba' -o -name visuals.toml \) \
	    -exec sh -c 'out="$$1"; shift; for src do dst="$$out/$${src#content/art/}"; mkdir -p "$$(dirname "$$dst")" && install -m 644 "$$src" "$$dst" || exit; done' sh "$(APP)/Contents/Resources/art" {} +; \
	fi
	install -m 644 native/Info.plist "$(APP)/Contents/Info.plist"
	target_dir="$$(cargo metadata --frozen --no-deps --format-version 1 | plutil -extract target_directory raw -o - -)" && \
	  install -m 755 "$$target_dir/release/astral-explorers" "$(APP)/Contents/MacOS/astral-explorers"
	codesign --force --sign - "$(APP)"

server:
	cargo build --locked --release --no-default-features --features server --bin astral-server

# Verify the installed release without asking rustup to download a toolchain.
headless: export RUSTC := rustc
headless: export RUSTC_WRAPPER :=
headless:
	@for tool in rustc cargo; do \
		test "$$($$tool -V | cut -d ' ' -f2)" = "$(RUST_PIN)" || \
		{ echo "headless requires $$tool $(RUST_PIN)" >&2; exit 1; }; \
	done
	cargo test $(HEADLESS) --lib
	mkdir -p "$(REPORT)"
	cargo run $(HEADLESS) --example headless > "$(REPORT)/debug.txt"
	cargo run $(HEADLESS) --example headless --release > "$(REPORT)/release.txt"
	cmp "$(REPORT)/debug.txt" "$(REPORT)/release.txt"
	cargo run $(HEADLESS) --example checkpoint_restart --release > "$(REPORT)/restart.txt"
	cat "$(REPORT)/restart.txt"
	@set -e; { \
		echo "source=$$(git --no-optional-locks describe --always --dirty --abbrev=40 2>/dev/null || echo archive)"; \
		rustc -vV; cargo -V; \
		echo "profiles=dev,release flags=$(HEADLESS)"; \
		cksum Cargo.lock Cargo.toml content/parts.toml examples/headless.rs examples/checkpoint_restart.rs; \
		cat "$(REPORT)/release.txt"; \
	} > "$(REPORT)/manifest.txt"
	cat "$(REPORT)/manifest.txt"

# iOS/iPadOS simulator bundle (full Xcode + installed Rust target required).
IOS_TARGET ?= aarch64-apple-ios-sim
IOS_APP ?= $(or $(CARGO_TARGET_DIR),target)/ios/$(IOS_TARGET)/Astral Explorers.app
.PHONY: ios-app
ios-app:
	python3 tools/ios_app.py --target "$(IOS_TARGET)" --output "$(IOS_APP)"
