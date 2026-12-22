CXX := xcrun clang++
CPPFLAGS := -std=c++20 -O3 -Wall -Wextra -Wno-missing-field-initializers -IEngine
FRAMEWORKS := -framework Cocoa -framework Metal -framework MetalKit -framework QuartzCore -framework CoreGraphics -framework CoreText
BIN := build/hewn

.PHONY: all play arm body blood
all: $(BIN)

$(BIN): Engine/*.mm Engine/*.hpp Makefile
	@mkdir -p build
	$(CXX) $(CPPFLAGS) -mmacosx-version-min=14.0 -fobjc-arc Engine/*.mm $(FRAMEWORKS) -o $@

play: $(BIN)
	./$(BIN)

blood: $(BIN)
	./$(BIN) --shot blood

body: $(BIN)
	./$(BIN) --shot body

arm: $(BIN)
	./$(BIN) --shot arm

# Optional on-device regression tests. A Metal device is required.
.PHONY: test-display test-controls
test-display: build/test-Display build/display-metal
	./build/test-Display
	MTL_DEBUG_LAYER=1 ./build/display-metal --save-dir build/DisplayTest

build/display-metal: Tests/DisplayMetal.mm Engine/*.hpp Makefile
	@mkdir -p build
	$(CXX) $(CPPFLAGS) -mmacosx-version-min=14.0 -fobjc-arc $< $(FRAMEWORKS) -o $@

# AppKit routes local mouse events through the actual inventory and workbench.
test-controls: build/display-controls
	./build/display-controls --shot store --size 3024x1964 --ui-scale 115 --render-scale 70 --save-dir build/DisplayTest
	./build/display-controls --shot workshop --size 2560x1440 --save-dir build/DisplayTest

build/display-controls: Trials/Display/Interaction.mm Engine/*.mm Engine/*.hpp Makefile
	@mkdir -p build
	$(CXX) $(CPPFLAGS) -mmacosx-version-min=14.0 -fobjc-arc $< $(FRAMEWORKS) -o $@

.PHONY: test
PHYSICS := Voronoi MaterialCells Vegetation StoneDamage EdgeWear BranchStrain Trample Ruin Valley Throw PlayModes Workshop Panels Display
PHYSICS += PhysicsKernels Home Forearm Human
PHYSICS += Physical Generated
PHYSICS_TESTS := $(addprefix build/test-,$(PHYSICS))

build/test-%: Tests/%.cpp Engine/*.hpp Makefile
	@mkdir -p build
	$(CXX) $(CPPFLAGS) $< -o $@

test: build/recipe-check $(PHYSICS_TESTS) build/foliage-check build/landing-check build/timberpath-check build/kerf-check build/dynamics-check build/debris-check build/windfall-check build/forest-check build/assembly-check build/treeparts-check build/check build/grass-check build/survival-check build/housing-check build/storage-check build/field-check build/archive-check
	./build/recipe-check
	./build/foliage-check
	./build/landing-check
	./build/timberpath-check
	./build/kerf-check
	./build/dynamics-check
	./build/debris-check
	./build/windfall-check
	./build/forest-check
	./build/assembly-check
	./build/treeparts-check
	./build/check
	./build/grass-check
	./build/survival-check
	./build/housing-check
	./build/storage-check
	./build/field-check
	./build/archive-check
	@set -e; for check in $(PHYSICS_TESTS); do echo "$$check"; ./$$check; done

build/foliage-check: Tests/FoliageContact.cpp Engine/*.hpp Makefile
	@mkdir -p build
	$(CXX) $(CPPFLAGS) $< -o $@

build/landing-check: Tests/Landing.cpp Engine/*.hpp Makefile
	@mkdir -p build
	$(CXX) $(CPPFLAGS) $< -o $@

build/timberpath-check: Tests/TimberPath.cpp Engine/*.hpp Makefile
	@mkdir -p build
	$(CXX) $(CPPFLAGS) $< -o $@

build/kerf-check: Tests/Kerf.cpp Engine/*.hpp Makefile
	@mkdir -p build
	$(CXX) $(CPPFLAGS) $< -o $@

build/dynamics-check: Tests/TimberDynamics.cpp Engine/*.hpp Makefile
	@mkdir -p build
	$(CXX) $(CPPFLAGS) $< -o $@

build/debris-check: Tests/WoodDebris.cpp Engine/*.hpp Makefile
	@mkdir -p build
	$(CXX) $(CPPFLAGS) $< -o $@

build/windfall-check: Tests/Windfall.cpp Engine/*.hpp Makefile
	@mkdir -p build
	$(CXX) $(CPPFLAGS) $< -o $@

build/forest-bench: Tests/ForestBench.cpp Engine/*.hpp Makefile
	@mkdir -p build
	$(CXX) $(CPPFLAGS) $< -o $@

build/forest-check: Tests/Forest.cpp Engine/*.hpp Makefile
	@mkdir -p build
	$(CXX) $(CPPFLAGS) $< -o $@

build/assembly-check: Tests/Assembly.cpp Engine/*.hpp Makefile
	@mkdir -p build
	$(CXX) $(CPPFLAGS) $< -o $@

build/treeparts-check: Tests/TreeParts.cpp Engine/*.hpp Makefile
	@mkdir -p build
	$(CXX) $(CPPFLAGS) $< -o $@

build/check: Tests/Matter.cpp Engine/*.hpp Makefile
	@mkdir -p build
	$(CXX) $(CPPFLAGS) $< -o $@

build/grass-check: Tests/Meadow.cpp Engine/*.hpp Makefile
	@mkdir -p build
	$(CXX) $(CPPFLAGS) $< -o $@

build/survival-check: Tests/Survival.cpp Engine/*.hpp Makefile
	@mkdir -p build
	$(CXX) $(CPPFLAGS) $< -o $@

build/housing-check: Tests/Housing.cpp Engine/*.hpp Makefile
	@mkdir -p build
	$(CXX) $(CPPFLAGS) $< -o $@

build/storage-check: Tests/Storage.cpp Engine/*.hpp Makefile
	@mkdir -p build
	$(CXX) $(CPPFLAGS) $< -o $@

build/field-check: Tests/Field.cpp Engine/*.hpp Makefile
	@mkdir -p build
	$(CXX) $(CPPFLAGS) $< -o $@

build/archive-check: Tests/Archive.cpp Engine/*.hpp Makefile
	@mkdir -p build
	$(CXX) $(CPPFLAGS) $< -o $@

build/bench: Tests/Bench.cpp Engine/*.hpp Makefile
	@mkdir -p build
	$(CXX) $(CPPFLAGS) $< -o $@

build/valley-field: Trials/Landscape/Field.mm Trials/Landscape/Expedition.hpp Engine/*.hpp Makefile
	@mkdir -p build
	$(CXX) $(CPPFLAGS) -mmacosx-version-min=14.0 -fobjc-arc $< $(FRAMEWORKS) -o $@

.PHONY: test-seeds test-expedition test-valley
test-valley: build/test-Generated build/test-ValleyFall
	./build/test-Generated
	./build/test-ValleyFall

build/test-ValleyFall: Trials/Landscape/Expedition.hpp

test-seeds: build/test-ValleySeeds
	./build/test-ValleySeeds 100 > build/valley-starts.csv

test-expedition: build/expedition
	./build/expedition 7

build/expedition: Trials/Landscape/Expedition.cpp Trials/Landscape/Expedition.hpp Engine/*.hpp
	@mkdir -p build
	$(CXX) $(CPPFLAGS) $< -o $@

.PHONY: bench
bench: build/bench build/forest-bench
	./build/bench
	./build/forest-bench

APP := Output/Hewn.app
.PHONY: app practice package
app: $(BIN) Engine/Info.plist Engine/Hewn.icns Shaders/*.metal
	@mkdir -p $(APP)/Contents/MacOS $(APP)/Contents/Resources/Shaders
	cp $(BIN) $(APP)/Contents/MacOS/hewn
	cp Engine/Info.plist $(APP)/Contents/Info.plist
	cp Engine/Hewn.icns $(APP)/Contents/Resources/
	cp Shaders/*.metal $(APP)/Contents/Resources/Shaders/
	codesign --force --sign - $(APP)
	codesign --verify --strict $(APP)

package: app
	ditto -c -k --keepParent $(APP) Output/Hewn.app.zip
	unzip -tq Output/Hewn.app.zip

# A local practice run acquired through normal gathering and assembly.
practice: $(BIN)
	./$(BIN) --shot practice --save build/practice.hewn --png build/practice.png
	./$(BIN) --resume build/practice.hewn --save-dir Saves/Practice


build/recipe-check: Tests/Recipes.mm Engine/*.hpp Makefile
	@mkdir -p build
	$(CXX) $(CPPFLAGS) -fobjc-arc $< -framework Foundation -o $@

.PHONY: recipe-example
recipe-example: build/share-check
	./build/share-check

build/share-check: Trials/Survival/Recipes.mm Engine/*.hpp Makefile
	@mkdir -p build
	$(CXX) $(CPPFLAGS) -fobjc-arc $< -framework Foundation -o $@

.PHONY: test-metal-bed
build/metal-bed-check: Tests/MetalBed.mm Engine/*.hpp Shaders/Bed.metal Makefile
	@mkdir -p build
	$(CXX) $(CPPFLAGS) -mmacosx-version-min=14.0 -fobjc-arc $< -framework Foundation -framework Metal -o $@

test-metal-bed: build/metal-bed-check
	./build/metal-bed-check
