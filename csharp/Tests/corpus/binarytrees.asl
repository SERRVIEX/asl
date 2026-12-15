module Example
{
    // The binary-trees benchmark: build a tree, walk it, throw it away, several million times.
    //
    // This is the allocator and the collector, and almost nothing else. Every other example here
    // allocates a little and then works; this one does nothing BUT allocate, which is what a game does
    // when it spawns and drops objects every frame. The trees are built to be discarded immediately,
    // so a generational collector should see almost everything die young - and one that does not will
    // show it here and nowhere else.

    public class TreeNode
    {
        public left: TreeNode;
        public right: TreeNode;
        public TreeNode(left: TreeNode, right: TreeNode) { self.left = left; self.right = right; }
    }

    public static class Program
    {
        private const minDepth: int = 4;
        private const maxDepth: int = 16;

        private static function build(depth: int): TreeNode
        {
            if (depth <= 0) { return new TreeNode(null, null); }
            return new TreeNode(build(depth - 1), build(depth - 1));
        }

        // Every node, so the whole tree has to stay reachable while it is walked.
        private static function count(node: TreeNode): int
        {
            if (node.left == null) { return 1; }
            return 1 + count(node.left) + count(node.right);
        }

        public static function run(): string
        {
            let text = "";

            // One oversized tree, built and dropped before anything else - the peak this run reaches.
            const stretch = maxDepth + 1;
            text = text + "stretch " + stretch + ": " + count(build(stretch)) + "\n";

            // Held for the whole run, so the collector has something old to keep tracing.
            const longLived = build(maxDepth);

            let depth = minDepth;
            while (depth <= maxDepth)
            {
                const rounds = 1 << (maxDepth - depth + minDepth);
                let total = 0;
                for (let i = 0; i < rounds; i++) { total = total + count(build(depth)); }
                text = text + rounds + " trees of depth " + depth + ": " + total + "\n";
                depth = depth + 2;
            }

            text = text + "long-lived " + maxDepth + ": " + count(longLived) + "\n";
            return text;
        }
    }
}
