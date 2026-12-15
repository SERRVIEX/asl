module System.Collections
{
    import { Func, Action } from System;

    /**
     * A collection in order, read by index.
     *
     * A collection with an order, so a position means something.
     */
    public interface IReadOnlyList<T> extends IReadOnlyCollection<T>
    {
        function get(index: int): T;
        function indexOf(value: T): int;
        function last(): T;
        function first(): T;
        function findIndex(test: Func<T, bool>): int;
        function find(test: Func<T, bool>, fallback: T): T;
        function slice(start: int, count: int): List<T>;
        function where(keep: Func<T, bool>): List<T>;
        function select<R>(change: Func<T, R>): List<R>;
        function select<R>(change: Func<T, int, R>): List<R>;
        function some(): bool;
        function some(test: Func<T, bool>): bool;
        function all(test: Func<T, bool>): bool;
        function count(test: Func<T, bool>): int;
        function sum(pick: Func<T, int>): int;
        function sum(pick: Func<T, long>): long;
        function sum(pick: Func<T, double>): double;
        function average(pick: Func<T, double>): double;
        function minBy(key: Func<T, double>): T;
        function maxBy(key: Func<T, double>): T;
        function first(test: Func<T, bool>): T;
        function firstOrDefault(test: Func<T, bool>): T;
        function orderBy(key: Func<T, double>): List<T>;
        function orderByDescending(key: Func<T, double>): List<T>;
        function take(count: int): List<T>;
        function skip(count: int): List<T>;
        function toList(): List<T>;
        function forEach(act: Action<T>);
        function toArray(): T[];

    }

    /** A list that can be changed by index. */
    public interface IList<T> extends IReadOnlyList<T>
    {
        function set(index: int, value: T);
        function insert(index: int, value: T);
        function removeAt(index: int);
    }
}
