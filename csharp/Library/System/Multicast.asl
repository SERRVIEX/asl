module System
{
    // C#'s multicast delegates. Every function type joins with `+` and parts with `-`, as C#'s delegates do with
    // Delegate.Combine and Delegate.Remove, so a function-typed field is an event:
    //
    //     public changed: Action<int>;
    //     health.changed += hud.onHp;      // changed = changed + hud.onHp
    //     health.changed -= hud.onHp;
    //     self.changed?.invoke(self.hp);   // every one of them, in the order they were added
    //
    // The compiler makes `a + b` and `a - b` calls to these classes' `combine` and `remove`: a joined function is one
    // of their `invoke`s, its list never changed after it is made. Up to four arguments, as Action and Func.

    /** Not for apps: what the joined functions are made of. */
    public static class Multicasts
    {
        /** What a function was made on: the object of `hud.onHp`, a joined function's list, null for a plain function. */
        public extern static function targetOf(f: any): any;
    }

    /** Not for apps: what `a + b` makes of two functions of this shape. */
    public final class Multicast
    {
        private list: Action[];

        private Multicast(list: Action[]) { self.list = list; }

        /** Calls each, in order: the list as it was made (a `+=` meanwhile makes another). */
        public function invoke()
        {
            const now = self.list;
            for (let i = 0; i < now.length; i++) { now[i](); }
        }

        // What a function is made of: a joined one's list, any other is a list of one
        private static function listOf(f: Action): Action[]
        {
            const target = Multicasts.targetOf(f);
            if (target is Multicast) { return (target as Multicast).list; }
            const one = new Action[1];
            one[0] = f;
            return one;
        }

        // A list as one function: none is null, one is itself
        private static function of(list: Action[]): Action
        {
            if (list.length == 0) { return null; }
            if (list.length == 1) { return list[0]; }
            return new Multicast(list).invoke;
        }

        /** `a + b`: `a`'s functions, then `b`'s (C#'s `Delegate.Combine`); a null side is nothing. */
        public static function combine(a: Action, b: Action): Action
        {
            if (a == null) { return b; }
            if (b == null) { return a; }
            const x = Multicast.listOf(a);
            const y = Multicast.listOf(b);
            const made = new Action[x.length + y.length];
            for (let i = 0; i < x.length; i++) { made[i] = x[i]; }
            for (let i = 0; i < y.length; i++) { made[x.length + i] = y[i]; }
            return new Multicast(made).invoke;
        }

        /** `a - b`: `a` without the last place `b`'s functions stand together in it (C#'s `Delegate.Remove`): `a` itself
         * when they do not, null when nothing is left. */
        public static function remove(a: Action, b: Action): Action
        {
            if (a == null || b == null) { return a; }
            const x = Multicast.listOf(a);
            const y = Multicast.listOf(b);
            for (let at = x.length - y.length; at >= 0; at--)
            {
                let same = true;
                for (let i = 0; i < y.length && same; i++) { same = x[at + i] == y[i]; }
                if (!same) { continue; }
                const left = new Action[x.length - y.length];
                for (let i = 0; i < at; i++) { left[i] = x[i]; }
                for (let i = at + y.length; i < x.length; i++) { left[i - y.length] = x[i]; }
                return Multicast.of(left);
            }
            return a;
        }
    }

    /** Not for apps: what `a + b` makes of two functions of this shape. */
    public final class Multicast<T1>
    {
        private list: Action<T1>[];

        private Multicast(list: Action<T1>[]) { self.list = list; }

        /** Calls each, in order: the list as it was made (a `+=` meanwhile makes another). */
        public function invoke(a: T1)
        {
            const now = self.list;
            for (let i = 0; i < now.length; i++) { now[i](a); }
        }

        // What a function is made of: a joined one's list, any other is a list of one
        private static function listOf(f: Action<T1>): Action<T1>[]
        {
            const target = Multicasts.targetOf(f);
            if (target is Multicast<T1>) { return (target as Multicast<T1>).list; }
            const one = new Action<T1>[1];
            one[0] = f;
            return one;
        }

        // A list as one function: none is null, one is itself
        private static function of(list: Action<T1>[]): Action<T1>
        {
            if (list.length == 0) { return null; }
            if (list.length == 1) { return list[0]; }
            return new Multicast<T1>(list).invoke;
        }

        /** `a + b`: `a`'s functions, then `b`'s (C#'s `Delegate.Combine`); a null side is nothing. */
        public static function combine(a: Action<T1>, b: Action<T1>): Action<T1>
        {
            if (a == null) { return b; }
            if (b == null) { return a; }
            const x = Multicast<T1>.listOf(a);
            const y = Multicast<T1>.listOf(b);
            const made = new Action<T1>[x.length + y.length];
            for (let i = 0; i < x.length; i++) { made[i] = x[i]; }
            for (let i = 0; i < y.length; i++) { made[x.length + i] = y[i]; }
            return new Multicast<T1>(made).invoke;
        }

        /** `a - b`: `a` without the last place `b`'s functions stand together in it (C#'s `Delegate.Remove`): `a` itself
         * when they do not, null when nothing is left. */
        public static function remove(a: Action<T1>, b: Action<T1>): Action<T1>
        {
            if (a == null || b == null) { return a; }
            const x = Multicast<T1>.listOf(a);
            const y = Multicast<T1>.listOf(b);
            for (let at = x.length - y.length; at >= 0; at--)
            {
                let same = true;
                for (let i = 0; i < y.length && same; i++) { same = x[at + i] == y[i]; }
                if (!same) { continue; }
                const left = new Action<T1>[x.length - y.length];
                for (let i = 0; i < at; i++) { left[i] = x[i]; }
                for (let i = at + y.length; i < x.length; i++) { left[i - y.length] = x[i]; }
                return Multicast<T1>.of(left);
            }
            return a;
        }
    }

    /** Not for apps: what `a + b` makes of two functions of this shape. */
    public final class Multicast<T1, T2>
    {
        private list: Action<T1, T2>[];

        private Multicast(list: Action<T1, T2>[]) { self.list = list; }

        /** Calls each, in order: the list as it was made (a `+=` meanwhile makes another). */
        public function invoke(a: T1, b: T2)
        {
            const now = self.list;
            for (let i = 0; i < now.length; i++) { now[i](a, b); }
        }

        // What a function is made of: a joined one's list, any other is a list of one
        private static function listOf(f: Action<T1, T2>): Action<T1, T2>[]
        {
            const target = Multicasts.targetOf(f);
            if (target is Multicast<T1, T2>) { return (target as Multicast<T1, T2>).list; }
            const one = new Action<T1, T2>[1];
            one[0] = f;
            return one;
        }

        // A list as one function: none is null, one is itself
        private static function of(list: Action<T1, T2>[]): Action<T1, T2>
        {
            if (list.length == 0) { return null; }
            if (list.length == 1) { return list[0]; }
            return new Multicast<T1, T2>(list).invoke;
        }

        /** `a + b`: `a`'s functions, then `b`'s (C#'s `Delegate.Combine`); a null side is nothing. */
        public static function combine(a: Action<T1, T2>, b: Action<T1, T2>): Action<T1, T2>
        {
            if (a == null) { return b; }
            if (b == null) { return a; }
            const x = Multicast<T1, T2>.listOf(a);
            const y = Multicast<T1, T2>.listOf(b);
            const made = new Action<T1, T2>[x.length + y.length];
            for (let i = 0; i < x.length; i++) { made[i] = x[i]; }
            for (let i = 0; i < y.length; i++) { made[x.length + i] = y[i]; }
            return new Multicast<T1, T2>(made).invoke;
        }

        /** `a - b`: `a` without the last place `b`'s functions stand together in it (C#'s `Delegate.Remove`): `a` itself
         * when they do not, null when nothing is left. */
        public static function remove(a: Action<T1, T2>, b: Action<T1, T2>): Action<T1, T2>
        {
            if (a == null || b == null) { return a; }
            const x = Multicast<T1, T2>.listOf(a);
            const y = Multicast<T1, T2>.listOf(b);
            for (let at = x.length - y.length; at >= 0; at--)
            {
                let same = true;
                for (let i = 0; i < y.length && same; i++) { same = x[at + i] == y[i]; }
                if (!same) { continue; }
                const left = new Action<T1, T2>[x.length - y.length];
                for (let i = 0; i < at; i++) { left[i] = x[i]; }
                for (let i = at + y.length; i < x.length; i++) { left[i - y.length] = x[i]; }
                return Multicast<T1, T2>.of(left);
            }
            return a;
        }
    }

    /** Not for apps: what `a + b` makes of two functions of this shape. */
    public final class Multicast<T1, T2, T3>
    {
        private list: Action<T1, T2, T3>[];

        private Multicast(list: Action<T1, T2, T3>[]) { self.list = list; }

        /** Calls each, in order: the list as it was made (a `+=` meanwhile makes another). */
        public function invoke(a: T1, b: T2, c: T3)
        {
            const now = self.list;
            for (let i = 0; i < now.length; i++) { now[i](a, b, c); }
        }

        // What a function is made of: a joined one's list, any other is a list of one
        private static function listOf(f: Action<T1, T2, T3>): Action<T1, T2, T3>[]
        {
            const target = Multicasts.targetOf(f);
            if (target is Multicast<T1, T2, T3>) { return (target as Multicast<T1, T2, T3>).list; }
            const one = new Action<T1, T2, T3>[1];
            one[0] = f;
            return one;
        }

        // A list as one function: none is null, one is itself
        private static function of(list: Action<T1, T2, T3>[]): Action<T1, T2, T3>
        {
            if (list.length == 0) { return null; }
            if (list.length == 1) { return list[0]; }
            return new Multicast<T1, T2, T3>(list).invoke;
        }

        /** `a + b`: `a`'s functions, then `b`'s (C#'s `Delegate.Combine`); a null side is nothing. */
        public static function combine(a: Action<T1, T2, T3>, b: Action<T1, T2, T3>): Action<T1, T2, T3>
        {
            if (a == null) { return b; }
            if (b == null) { return a; }
            const x = Multicast<T1, T2, T3>.listOf(a);
            const y = Multicast<T1, T2, T3>.listOf(b);
            const made = new Action<T1, T2, T3>[x.length + y.length];
            for (let i = 0; i < x.length; i++) { made[i] = x[i]; }
            for (let i = 0; i < y.length; i++) { made[x.length + i] = y[i]; }
            return new Multicast<T1, T2, T3>(made).invoke;
        }

        /** `a - b`: `a` without the last place `b`'s functions stand together in it (C#'s `Delegate.Remove`): `a` itself
         * when they do not, null when nothing is left. */
        public static function remove(a: Action<T1, T2, T3>, b: Action<T1, T2, T3>): Action<T1, T2, T3>
        {
            if (a == null || b == null) { return a; }
            const x = Multicast<T1, T2, T3>.listOf(a);
            const y = Multicast<T1, T2, T3>.listOf(b);
            for (let at = x.length - y.length; at >= 0; at--)
            {
                let same = true;
                for (let i = 0; i < y.length && same; i++) { same = x[at + i] == y[i]; }
                if (!same) { continue; }
                const left = new Action<T1, T2, T3>[x.length - y.length];
                for (let i = 0; i < at; i++) { left[i] = x[i]; }
                for (let i = at + y.length; i < x.length; i++) { left[i - y.length] = x[i]; }
                return Multicast<T1, T2, T3>.of(left);
            }
            return a;
        }
    }

    /** Not for apps: what `a + b` makes of two functions of this shape. */
    public final class Multicast<T1, T2, T3, T4>
    {
        private list: Action<T1, T2, T3, T4>[];

        private Multicast(list: Action<T1, T2, T3, T4>[]) { self.list = list; }

        /** Calls each, in order: the list as it was made (a `+=` meanwhile makes another). */
        public function invoke(a: T1, b: T2, c: T3, d: T4)
        {
            const now = self.list;
            for (let i = 0; i < now.length; i++) { now[i](a, b, c, d); }
        }

        // What a function is made of: a joined one's list, any other is a list of one
        private static function listOf(f: Action<T1, T2, T3, T4>): Action<T1, T2, T3, T4>[]
        {
            const target = Multicasts.targetOf(f);
            if (target is Multicast<T1, T2, T3, T4>) { return (target as Multicast<T1, T2, T3, T4>).list; }
            const one = new Action<T1, T2, T3, T4>[1];
            one[0] = f;
            return one;
        }

        // A list as one function: none is null, one is itself
        private static function of(list: Action<T1, T2, T3, T4>[]): Action<T1, T2, T3, T4>
        {
            if (list.length == 0) { return null; }
            if (list.length == 1) { return list[0]; }
            return new Multicast<T1, T2, T3, T4>(list).invoke;
        }

        /** `a + b`: `a`'s functions, then `b`'s (C#'s `Delegate.Combine`); a null side is nothing. */
        public static function combine(a: Action<T1, T2, T3, T4>, b: Action<T1, T2, T3, T4>): Action<T1, T2, T3, T4>
        {
            if (a == null) { return b; }
            if (b == null) { return a; }
            const x = Multicast<T1, T2, T3, T4>.listOf(a);
            const y = Multicast<T1, T2, T3, T4>.listOf(b);
            const made = new Action<T1, T2, T3, T4>[x.length + y.length];
            for (let i = 0; i < x.length; i++) { made[i] = x[i]; }
            for (let i = 0; i < y.length; i++) { made[x.length + i] = y[i]; }
            return new Multicast<T1, T2, T3, T4>(made).invoke;
        }

        /** `a - b`: `a` without the last place `b`'s functions stand together in it (C#'s `Delegate.Remove`): `a` itself
         * when they do not, null when nothing is left. */
        public static function remove(a: Action<T1, T2, T3, T4>, b: Action<T1, T2, T3, T4>): Action<T1, T2, T3, T4>
        {
            if (a == null || b == null) { return a; }
            const x = Multicast<T1, T2, T3, T4>.listOf(a);
            const y = Multicast<T1, T2, T3, T4>.listOf(b);
            for (let at = x.length - y.length; at >= 0; at--)
            {
                let same = true;
                for (let i = 0; i < y.length && same; i++) { same = x[at + i] == y[i]; }
                if (!same) { continue; }
                const left = new Action<T1, T2, T3, T4>[x.length - y.length];
                for (let i = 0; i < at; i++) { left[i] = x[i]; }
                for (let i = at + y.length; i < x.length; i++) { left[i - y.length] = x[i]; }
                return Multicast<T1, T2, T3, T4>.of(left);
            }
            return a;
        }
    }

    /** Not for apps: what `a + b` makes of two functions of this shape (it gives the last one's result, as C#'s). */
    public final class MulticastFunc<TResult>
    {
        private list: Func<TResult>[];

        private MulticastFunc(list: Func<TResult>[]) { self.list = list; }

        /** Calls each, in order: the list as it was made (a `+=` meanwhile makes another). */
        public function invoke(): TResult
        {
            const now = self.list;
            let last: TResult;
            for (let i = 0; i < now.length; i++) { last = now[i](); }
            return last;
        }

        // What a function is made of: a joined one's list, any other is a list of one
        private static function listOf(f: Func<TResult>): Func<TResult>[]
        {
            const target = Multicasts.targetOf(f);
            if (target is MulticastFunc<TResult>) { return (target as MulticastFunc<TResult>).list; }
            const one = new Func<TResult>[1];
            one[0] = f;
            return one;
        }

        // A list as one function: none is null, one is itself
        private static function of(list: Func<TResult>[]): Func<TResult>
        {
            if (list.length == 0) { return null; }
            if (list.length == 1) { return list[0]; }
            return new MulticastFunc<TResult>(list).invoke;
        }

        /** `a + b`: `a`'s functions, then `b`'s (C#'s `Delegate.Combine`); a null side is nothing. */
        public static function combine(a: Func<TResult>, b: Func<TResult>): Func<TResult>
        {
            if (a == null) { return b; }
            if (b == null) { return a; }
            const x = MulticastFunc<TResult>.listOf(a);
            const y = MulticastFunc<TResult>.listOf(b);
            const made = new Func<TResult>[x.length + y.length];
            for (let i = 0; i < x.length; i++) { made[i] = x[i]; }
            for (let i = 0; i < y.length; i++) { made[x.length + i] = y[i]; }
            return new MulticastFunc<TResult>(made).invoke;
        }

        /** `a - b`: `a` without the last place `b`'s functions stand together in it (C#'s `Delegate.Remove`): `a` itself
         * when they do not, null when nothing is left. */
        public static function remove(a: Func<TResult>, b: Func<TResult>): Func<TResult>
        {
            if (a == null || b == null) { return a; }
            const x = MulticastFunc<TResult>.listOf(a);
            const y = MulticastFunc<TResult>.listOf(b);
            for (let at = x.length - y.length; at >= 0; at--)
            {
                let same = true;
                for (let i = 0; i < y.length && same; i++) { same = x[at + i] == y[i]; }
                if (!same) { continue; }
                const left = new Func<TResult>[x.length - y.length];
                for (let i = 0; i < at; i++) { left[i] = x[i]; }
                for (let i = at + y.length; i < x.length; i++) { left[i - y.length] = x[i]; }
                return MulticastFunc<TResult>.of(left);
            }
            return a;
        }
    }

    /** Not for apps: what `a + b` makes of two functions of this shape (it gives the last one's result, as C#'s). */
    public final class MulticastFunc<T1, TResult>
    {
        private list: Func<T1, TResult>[];

        private MulticastFunc(list: Func<T1, TResult>[]) { self.list = list; }

        /** Calls each, in order: the list as it was made (a `+=` meanwhile makes another). */
        public function invoke(a: T1): TResult
        {
            const now = self.list;
            let last: TResult;
            for (let i = 0; i < now.length; i++) { last = now[i](a); }
            return last;
        }

        // What a function is made of: a joined one's list, any other is a list of one
        private static function listOf(f: Func<T1, TResult>): Func<T1, TResult>[]
        {
            const target = Multicasts.targetOf(f);
            if (target is MulticastFunc<T1, TResult>) { return (target as MulticastFunc<T1, TResult>).list; }
            const one = new Func<T1, TResult>[1];
            one[0] = f;
            return one;
        }

        // A list as one function: none is null, one is itself
        private static function of(list: Func<T1, TResult>[]): Func<T1, TResult>
        {
            if (list.length == 0) { return null; }
            if (list.length == 1) { return list[0]; }
            return new MulticastFunc<T1, TResult>(list).invoke;
        }

        /** `a + b`: `a`'s functions, then `b`'s (C#'s `Delegate.Combine`); a null side is nothing. */
        public static function combine(a: Func<T1, TResult>, b: Func<T1, TResult>): Func<T1, TResult>
        {
            if (a == null) { return b; }
            if (b == null) { return a; }
            const x = MulticastFunc<T1, TResult>.listOf(a);
            const y = MulticastFunc<T1, TResult>.listOf(b);
            const made = new Func<T1, TResult>[x.length + y.length];
            for (let i = 0; i < x.length; i++) { made[i] = x[i]; }
            for (let i = 0; i < y.length; i++) { made[x.length + i] = y[i]; }
            return new MulticastFunc<T1, TResult>(made).invoke;
        }

        /** `a - b`: `a` without the last place `b`'s functions stand together in it (C#'s `Delegate.Remove`): `a` itself
         * when they do not, null when nothing is left. */
        public static function remove(a: Func<T1, TResult>, b: Func<T1, TResult>): Func<T1, TResult>
        {
            if (a == null || b == null) { return a; }
            const x = MulticastFunc<T1, TResult>.listOf(a);
            const y = MulticastFunc<T1, TResult>.listOf(b);
            for (let at = x.length - y.length; at >= 0; at--)
            {
                let same = true;
                for (let i = 0; i < y.length && same; i++) { same = x[at + i] == y[i]; }
                if (!same) { continue; }
                const left = new Func<T1, TResult>[x.length - y.length];
                for (let i = 0; i < at; i++) { left[i] = x[i]; }
                for (let i = at + y.length; i < x.length; i++) { left[i - y.length] = x[i]; }
                return MulticastFunc<T1, TResult>.of(left);
            }
            return a;
        }
    }

    /** Not for apps: what `a + b` makes of two functions of this shape (it gives the last one's result, as C#'s). */
    public final class MulticastFunc<T1, T2, TResult>
    {
        private list: Func<T1, T2, TResult>[];

        private MulticastFunc(list: Func<T1, T2, TResult>[]) { self.list = list; }

        /** Calls each, in order: the list as it was made (a `+=` meanwhile makes another). */
        public function invoke(a: T1, b: T2): TResult
        {
            const now = self.list;
            let last: TResult;
            for (let i = 0; i < now.length; i++) { last = now[i](a, b); }
            return last;
        }

        // What a function is made of: a joined one's list, any other is a list of one
        private static function listOf(f: Func<T1, T2, TResult>): Func<T1, T2, TResult>[]
        {
            const target = Multicasts.targetOf(f);
            if (target is MulticastFunc<T1, T2, TResult>) { return (target as MulticastFunc<T1, T2, TResult>).list; }
            const one = new Func<T1, T2, TResult>[1];
            one[0] = f;
            return one;
        }

        // A list as one function: none is null, one is itself
        private static function of(list: Func<T1, T2, TResult>[]): Func<T1, T2, TResult>
        {
            if (list.length == 0) { return null; }
            if (list.length == 1) { return list[0]; }
            return new MulticastFunc<T1, T2, TResult>(list).invoke;
        }

        /** `a + b`: `a`'s functions, then `b`'s (C#'s `Delegate.Combine`); a null side is nothing. */
        public static function combine(a: Func<T1, T2, TResult>, b: Func<T1, T2, TResult>): Func<T1, T2, TResult>
        {
            if (a == null) { return b; }
            if (b == null) { return a; }
            const x = MulticastFunc<T1, T2, TResult>.listOf(a);
            const y = MulticastFunc<T1, T2, TResult>.listOf(b);
            const made = new Func<T1, T2, TResult>[x.length + y.length];
            for (let i = 0; i < x.length; i++) { made[i] = x[i]; }
            for (let i = 0; i < y.length; i++) { made[x.length + i] = y[i]; }
            return new MulticastFunc<T1, T2, TResult>(made).invoke;
        }

        /** `a - b`: `a` without the last place `b`'s functions stand together in it (C#'s `Delegate.Remove`): `a` itself
         * when they do not, null when nothing is left. */
        public static function remove(a: Func<T1, T2, TResult>, b: Func<T1, T2, TResult>): Func<T1, T2, TResult>
        {
            if (a == null || b == null) { return a; }
            const x = MulticastFunc<T1, T2, TResult>.listOf(a);
            const y = MulticastFunc<T1, T2, TResult>.listOf(b);
            for (let at = x.length - y.length; at >= 0; at--)
            {
                let same = true;
                for (let i = 0; i < y.length && same; i++) { same = x[at + i] == y[i]; }
                if (!same) { continue; }
                const left = new Func<T1, T2, TResult>[x.length - y.length];
                for (let i = 0; i < at; i++) { left[i] = x[i]; }
                for (let i = at + y.length; i < x.length; i++) { left[i - y.length] = x[i]; }
                return MulticastFunc<T1, T2, TResult>.of(left);
            }
            return a;
        }
    }

    /** Not for apps: what `a + b` makes of two functions of this shape (it gives the last one's result, as C#'s). */
    public final class MulticastFunc<T1, T2, T3, TResult>
    {
        private list: Func<T1, T2, T3, TResult>[];

        private MulticastFunc(list: Func<T1, T2, T3, TResult>[]) { self.list = list; }

        /** Calls each, in order: the list as it was made (a `+=` meanwhile makes another). */
        public function invoke(a: T1, b: T2, c: T3): TResult
        {
            const now = self.list;
            let last: TResult;
            for (let i = 0; i < now.length; i++) { last = now[i](a, b, c); }
            return last;
        }

        // What a function is made of: a joined one's list, any other is a list of one
        private static function listOf(f: Func<T1, T2, T3, TResult>): Func<T1, T2, T3, TResult>[]
        {
            const target = Multicasts.targetOf(f);
            if (target is MulticastFunc<T1, T2, T3, TResult>) { return (target as MulticastFunc<T1, T2, T3, TResult>).list; }
            const one = new Func<T1, T2, T3, TResult>[1];
            one[0] = f;
            return one;
        }

        // A list as one function: none is null, one is itself
        private static function of(list: Func<T1, T2, T3, TResult>[]): Func<T1, T2, T3, TResult>
        {
            if (list.length == 0) { return null; }
            if (list.length == 1) { return list[0]; }
            return new MulticastFunc<T1, T2, T3, TResult>(list).invoke;
        }

        /** `a + b`: `a`'s functions, then `b`'s (C#'s `Delegate.Combine`); a null side is nothing. */
        public static function combine(a: Func<T1, T2, T3, TResult>, b: Func<T1, T2, T3, TResult>): Func<T1, T2, T3, TResult>
        {
            if (a == null) { return b; }
            if (b == null) { return a; }
            const x = MulticastFunc<T1, T2, T3, TResult>.listOf(a);
            const y = MulticastFunc<T1, T2, T3, TResult>.listOf(b);
            const made = new Func<T1, T2, T3, TResult>[x.length + y.length];
            for (let i = 0; i < x.length; i++) { made[i] = x[i]; }
            for (let i = 0; i < y.length; i++) { made[x.length + i] = y[i]; }
            return new MulticastFunc<T1, T2, T3, TResult>(made).invoke;
        }

        /** `a - b`: `a` without the last place `b`'s functions stand together in it (C#'s `Delegate.Remove`): `a` itself
         * when they do not, null when nothing is left. */
        public static function remove(a: Func<T1, T2, T3, TResult>, b: Func<T1, T2, T3, TResult>): Func<T1, T2, T3, TResult>
        {
            if (a == null || b == null) { return a; }
            const x = MulticastFunc<T1, T2, T3, TResult>.listOf(a);
            const y = MulticastFunc<T1, T2, T3, TResult>.listOf(b);
            for (let at = x.length - y.length; at >= 0; at--)
            {
                let same = true;
                for (let i = 0; i < y.length && same; i++) { same = x[at + i] == y[i]; }
                if (!same) { continue; }
                const left = new Func<T1, T2, T3, TResult>[x.length - y.length];
                for (let i = 0; i < at; i++) { left[i] = x[i]; }
                for (let i = at + y.length; i < x.length; i++) { left[i - y.length] = x[i]; }
                return MulticastFunc<T1, T2, T3, TResult>.of(left);
            }
            return a;
        }
    }

    /** Not for apps: what `a + b` makes of two functions of this shape (it gives the last one's result, as C#'s). */
    public final class MulticastFunc<T1, T2, T3, T4, TResult>
    {
        private list: Func<T1, T2, T3, T4, TResult>[];

        private MulticastFunc(list: Func<T1, T2, T3, T4, TResult>[]) { self.list = list; }

        /** Calls each, in order: the list as it was made (a `+=` meanwhile makes another). */
        public function invoke(a: T1, b: T2, c: T3, d: T4): TResult
        {
            const now = self.list;
            let last: TResult;
            for (let i = 0; i < now.length; i++) { last = now[i](a, b, c, d); }
            return last;
        }

        // What a function is made of: a joined one's list, any other is a list of one
        private static function listOf(f: Func<T1, T2, T3, T4, TResult>): Func<T1, T2, T3, T4, TResult>[]
        {
            const target = Multicasts.targetOf(f);
            if (target is MulticastFunc<T1, T2, T3, T4, TResult>) { return (target as MulticastFunc<T1, T2, T3, T4, TResult>).list; }
            const one = new Func<T1, T2, T3, T4, TResult>[1];
            one[0] = f;
            return one;
        }

        // A list as one function: none is null, one is itself
        private static function of(list: Func<T1, T2, T3, T4, TResult>[]): Func<T1, T2, T3, T4, TResult>
        {
            if (list.length == 0) { return null; }
            if (list.length == 1) { return list[0]; }
            return new MulticastFunc<T1, T2, T3, T4, TResult>(list).invoke;
        }

        /** `a + b`: `a`'s functions, then `b`'s (C#'s `Delegate.Combine`); a null side is nothing. */
        public static function combine(a: Func<T1, T2, T3, T4, TResult>, b: Func<T1, T2, T3, T4, TResult>): Func<T1, T2, T3, T4, TResult>
        {
            if (a == null) { return b; }
            if (b == null) { return a; }
            const x = MulticastFunc<T1, T2, T3, T4, TResult>.listOf(a);
            const y = MulticastFunc<T1, T2, T3, T4, TResult>.listOf(b);
            const made = new Func<T1, T2, T3, T4, TResult>[x.length + y.length];
            for (let i = 0; i < x.length; i++) { made[i] = x[i]; }
            for (let i = 0; i < y.length; i++) { made[x.length + i] = y[i]; }
            return new MulticastFunc<T1, T2, T3, T4, TResult>(made).invoke;
        }

        /** `a - b`: `a` without the last place `b`'s functions stand together in it (C#'s `Delegate.Remove`): `a` itself
         * when they do not, null when nothing is left. */
        public static function remove(a: Func<T1, T2, T3, T4, TResult>, b: Func<T1, T2, T3, T4, TResult>): Func<T1, T2, T3, T4, TResult>
        {
            if (a == null || b == null) { return a; }
            const x = MulticastFunc<T1, T2, T3, T4, TResult>.listOf(a);
            const y = MulticastFunc<T1, T2, T3, T4, TResult>.listOf(b);
            for (let at = x.length - y.length; at >= 0; at--)
            {
                let same = true;
                for (let i = 0; i < y.length && same; i++) { same = x[at + i] == y[i]; }
                if (!same) { continue; }
                const left = new Func<T1, T2, T3, T4, TResult>[x.length - y.length];
                for (let i = 0; i < at; i++) { left[i] = x[i]; }
                for (let i = at + y.length; i < x.length; i++) { left[i - y.length] = x[i]; }
                return MulticastFunc<T1, T2, T3, T4, TResult>.of(left);
            }
            return a;
        }
    }
}
