BIN := build/hewn
SAVES := build/practice.hewn

.PHONY: all play arm body blood
all:
	cargo build --release
	@mkdir -p build
	cp target/release/hewn $(BIN)

play: all
	$(BIN)

arm body blood: all
	$(BIN) --shot $@

# `make test ONLY=forest` runs one test. Every test is its own program.
# Tests build optimised, with the engine's assertions and overflow checks.
.PHONY: test test-display test-controls test-seeds test-expedition bench
CHECK := cargo test --profile checked
JOBS ?= 4
test:
	python3 Scripts/test.py --jobs $(JOBS) $(ONLY)

# On-device tests. A Metal device is required.
test-display:
	$(CHECK) --test display
	$(CHECK) --test metal_bed
	MTL_DEBUG_LAYER=1 $(CHECK) --test display_metal -- --save-dir build/DisplayTest

# AppKit routes local mouse events through the actual inventory and workbench.
test-controls: build/interaction
	./build/interaction --shot store --size 3024x1964 --ui-scale 115 --render-scale 70 --save-dir build/DisplayTest
	./build/interaction --shot workshop --size 2560x1440 --save-dir build/DisplayTest

test-seeds: build/valley-seeds
	./build/valley-seeds 100 > build/valley-starts.csv

test-expedition: build/expedition
	./build/expedition 7

bench:
	cargo bench

# Any trial program, for example `make build/frame-rate`.
.PHONY: always
build/%: always
	cargo build --release --example $(subst -,_,$*)
	@mkdir -p build
	cp target/release/examples/$(subst -,_,$*) $@

APP := Output/Hewn.app
.PHONY: app practice package
app: all
	@mkdir -p $(APP)/Contents/MacOS $(APP)/Contents/Resources/Shaders
	cp $(BIN) $(APP)/Contents/MacOS/hewn
	cp Game/Info.plist $(APP)/Contents/Info.plist
	cp Game/Hewn.icns $(APP)/Contents/Resources/
	cp Shaders/*.metal $(APP)/Contents/Resources/Shaders/
	mkdir -p $(APP)/Contents/Resources/Assets/Body $(APP)/Contents/Resources/Assets/Machines
	cp Assets/Body/* $(APP)/Contents/Resources/Assets/Body/
	cp Assets/Machines/* $(APP)/Contents/Resources/Assets/Machines/
	codesign --force --sign - $(APP)
	codesign --verify --strict $(APP)

package: app
	ditto -c -k --keepParent $(APP) Output/Hewn.app.zip
	unzip -tq Output/Hewn.app.zip

# A local practice run acquired through normal gathering and assembly.
practice: all
	@mkdir -p build
	$(BIN) --shot practice --save $(SAVES) --png build/practice.png
	$(BIN) --resume $(SAVES) --save-dir Saves/Practice
