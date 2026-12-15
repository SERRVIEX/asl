module System.Collections
{
    /**
     * An order given from outside a type: `compare(left, right)`, negative when `left` comes first, positive when
     * `right` does, 0 when either may. What a list sorts by when its items' own order (`compareTo`) is not the one
     * wanted - players by score, names ignoring case.
     *
     * @example
     * class ByScore implements IComparer<Player>
     * {
     *     public function compare(left: Player, right: Player): int { return right.score - left.score; }
     * }
     * players.sort(new ByScore());
     */
    public interface IComparer<T>
    {
        function compare(left: T, right: T): int;
    }
}
