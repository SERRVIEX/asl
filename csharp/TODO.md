# ASL development notes

## Compiler and runtime

These cases need regression tests in both implementations. Check each against the current
compiler before changing behavior.

- Check overload selection when an effect's cleanup writes a captured `let` inside a nested `.then`.
- Verify the order of object keys when two literals contain the same fields in a different order.
  Include a case that serializes both values with `JSON.stringify`.
- Exercise `Map<double, any>.set` through a virtual call. An unsupported conversion should produce
  a diagnostic at the method that uses it.
- Compare the behavior of module-level `let` and `const` declarations across library boundaries.

## UI library

- Check type inference for `StyleSheet.create`, especially arrays that combine several style objects.
- Review event types for drag, wheel and keyboard handlers that accept `any`.
- Review imports where the HTML and native modules expose different prop types under the same name.

## Contributing

Keep [the language guide](ASL.md) and [the UI guide](UI.md) in sync with the examples in
[the manual](Docs/docs/). Run the [shared tests](Tests/README.md) and check the examples using
the commands in the [repository README](../README.md#documentation).
