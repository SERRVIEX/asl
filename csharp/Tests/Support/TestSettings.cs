// The compiler's layout caches (Layout, RuntimeLayout) are static, and several test classes clear them
// before they start: run in parallel, one class clears what another is in the middle of using.
[assembly: Xunit.CollectionBehavior(DisableTestParallelization = true)]
