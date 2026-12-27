CXX ?= g++
CXXFLAGS ?= -O2 -fPIC -std=c++17 -Wall -Wextra
LDFLAGS ?= -shared -pthread
DIST ?= ../../dist
CORE ?= $(DIST)/libpenguinfx-core.so
TRANS ?= $(DIST)/libpenguinfx-trans.so
ABI = ../penguinfx-core-abi/include/pfx_core.h
TEST_DIR ?= ../../target/native-tests
TEST_FLAGS ?= -O1 -g -std=c++17 -Wall -Wextra -pthread

.PHONY: all clean test-offline

all: $(CORE) $(TRANS)

$(CORE): src/hook.cpp $(ABI)
	@mkdir -p $(DIST)
	$(CXX) $(CXXFLAGS) $(LDFLAGS) -Wl,-soname,libpenguinfx-core.so -o $@ $<

$(TRANS): ../penguinfx-trans/src/trans.cpp $(ABI) $(CORE)
	@mkdir -p $(DIST)
	$(CXX) $(CXXFLAGS) $(LDFLAGS) -Wl,-soname,libpenguinfx-trans.so -o $@ $< -L$(DIST) -lpenguinfx-core -Wl,-rpath,'$$ORIGIN' -ldl

test-offline:
	@mkdir -p $(TEST_DIR)
	$(CXX) $(TEST_FLAGS) ../../tests/core_offline.cpp -o $(TEST_DIR)/core_offline
	$(CXX) $(TEST_FLAGS) ../../tests/trans_offline.cpp -o $(TEST_DIR)/trans_offline
	$(TEST_DIR)/core_offline
	$(TEST_DIR)/trans_offline

clean:
	rm -f $(CORE) $(TRANS)
