# A translucent shell disarmed the experimental Windows surface path

## Observation

The isolated Windows build accepted the experimental switch but produced
no surface frames during a visible full-screen workload. The installed
opacity was 0.96. Standalone opaque renderer probes had passed.

## Cause

The view interpreted every successfully cached CPU frame with an available
device as a permanent graphics failure. The renderer deliberately uses
strips for translucent shells. By the time the application entered the
opaque alternate screen, the view had already disabled the bridge.

## Change

Clear the retained snapshot and imported resource on CPU fallback. Leave
the next frame eligible for a fresh decision. A rejected GPUI paint still
disables the path. No configuration changes or blocking lease waits are
needed.

## Verification rule

Exercise shell to alternate screen and back in one renderer. Check that
the final shell has an independent CPU baseline. Count accepted surface
frames during each visible workload before interpreting measurements.
The experiment does not change the shipping renderer.
