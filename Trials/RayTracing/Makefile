CXX := xcrun clang++
CPPFLAGS := -std=c++20 -O3 -Wall -Wextra -Wno-missing-field-initializers -IEngine
FRAMEWORKS := -framework Cocoa -framework Metal -framework MetalKit -framework QuartzCore -framework CoreGraphics
BIN := build/probe

.PHONY: all compare
all: $(BIN)

$(BIN): Engine/*.mm Engine/*.hpp Makefile
	@mkdir -p build
	$(CXX) $(CPPFLAGS) -fobjc-arc Engine/*.mm $(FRAMEWORKS) -o $@

compare: $(BIN)
	python3 compare.py
