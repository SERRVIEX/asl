namespace CrossLanguage;

internal static class BinaryTrees
{
    private class TreeNode(TreeNode? left, TreeNode? right)
    {
        public TreeNode? Left = left;
        public TreeNode? Right = right;
    }
    private const int MinDepth = 4, MaxDepth = 16;
    private static TreeNode Build(int depth) => depth <= 0
        ? new TreeNode(null, null) : new TreeNode(Build(depth - 1), Build(depth - 1));
    private static int Count(TreeNode node) => node.Left == null ? 1 : 1 + Count(node.Left) + Count(node.Right!);
    public static string Run()
    {
        int stretch = MaxDepth + 1;
        string text = "stretch " + stretch + ": " + Count(Build(stretch)) + "\n";
        var longLived = Build(MaxDepth);
        int depth = MinDepth;
        while (depth <= MaxDepth)
        {
            int rounds = 1 << (MaxDepth - depth + MinDepth);
            int total = 0;
            for (int i = 0; i < rounds; i++) total += Count(Build(depth));
            text += rounds + " trees of depth " + depth + ": " + total + "\n";
            depth += 2;
        }
        return text + "long-lived " + MaxDepth + ": " + Count(longLived) + "\n";
    }
}
