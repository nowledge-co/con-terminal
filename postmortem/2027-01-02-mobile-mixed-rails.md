# Mobile mixed box crossings

The mobile canvas shortened every stroke that met a double rail. This
preserved the open center of ╬ but also cut through the single axis of
╪ and ╫. A continuous single stroke now passes through both rails.
Turns and terminating strokes still stop at the rail.

The native checkpoint to WASM test now checks both crossing directions
and the intentionally empty center at three scales. Straight borders
alone cannot detect gaps inside a junction.
