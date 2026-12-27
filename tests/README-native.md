# Native offline tests

Run from the workspace root:

```sh
make -C crates/penguinfx-hook test-offline
make -C crates/penguinfx-hook test-offline TEST_DIR=../../target/native-tests-asan TEST_FLAGS="-O1 -g -std=c++17 -Wall -Wextra -pthread -fsanitize=address,undefined -fno-omit-frame-pointer"
```

These tests use a fake core and local socket pairs. They do not load vendor/sl.so, launch QQ, connect to a QQ instance, or perform real business requests.

The test targets exercise the custom core ABI and transport contracts, not the correctness of the native client ABI. Passing them is not evidence that the replacement backend can send real messages.

## Behavior and limitations

- Send ABI: a nonzero return rejects the request without any callback; zero accepts it and completes exactly once, possibly synchronously. Callback buffers are borrowed only for the callback duration.
- Transport buffers a synchronous completion until after ACK. Rejection produces ERROR without ACK. It supports the request/reply subset with request flags 0 or 1; other flag bits and receive-socket requests are rejected. This is not complete one-way flag compatibility.
- Each connection gets HELLO followed by a login snapshot, including zero/offline. UIN still comes from the validated PENGUINFX_UIN environment variable, not a real login provider. Continuous login changes and receive events are not implemented. The old temporary-file login trigger is removed.
- A connection object serializes writes and invalidates the descriptor on disconnect, preventing late callbacks from writing to a reused fd. A core that accepts but never completes still violates the ABI and can retain pending context; cancellation and shutdown are not implemented.
- Existing socket paths are not unlinked automatically. Initialization refuses occupied paths; stale sockets require deliberate cleanup.
- The unverified native OIDB path is disabled by default. PENGUINFX_EXPERIMENTAL_NATIVE_OIDB=1 opts into unresolved native ABI/ownership risks and is not a production safety guarantee. Fake callback tests cannot validate real pointer ownership.
- send_cmd and event subscriptions remain unsupported (-ENOSYS); these changes do not restore real messaging.

Build without replacing deployment artifacts:

```sh
make -C crates/penguinfx-hook DIST=../../target/native-offline-build
```
