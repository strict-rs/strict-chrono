## `MappedLocalTime` is the core abstraction

`MappedLocalTime<T>` represents a single result, a fold with two results ordered earliest first, or a gap or lookup failure with no result. Call `.unique()` to preserve both candidates on failure, `.single()` to express all nonunique mappings as `None`, and `.earliest()` or `.latest()` to choose a side of a fold. The JavaScript host chooses its own side during local timezone transitions. Its offset can also be unavailable.
