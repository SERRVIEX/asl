module System
{
    import { List, Queue } from System.Collections;
    import { Debug } from System.Diagnostics;

    // Asynchrony: one thread, an event loop, and promises.
    //
    // Nothing here runs at the same time as anything else. A promise is a value that is not there yet;
    // `then` says what to do once it is, and that runs later, from the loop, never in the middle of
    // something else. An `async` function is a function that can stop at an `await` and be picked up
    // again where it stopped when the promise it waited for settles - the compiler turns it into a
    // state machine (`AsyncBody`) that an `AsyncRun` drives.
    //
    // The loop is the script's: the host drains its microtasks after every call into the script, and
    // runs its timers once a frame (`ASLScript.RunEventLoop()`). A script never blocks waiting.

    /** What a promise is, whatever it holds: what `await` and the loop reach, with the value as `any`. */
    public interface PromiseLike
    {
        // Runs one of the two, from the loop, once the promise has settled.
        function subscribe(onValue: Action<any>, onError: Action<Exception>);
        // Settles it: what an async function's `return` does to the promise its caller holds.
        function settle(value: any);
        function fail(reason: Exception);
        // Whether it has settled, either way.
        function settled(): bool;
        // What it settled with: the value, or its rejection thrown. Null while it is pending.
        function outcome(): any;
    }

    /**
     * A value that will be there later, or the reason it never will. Await it in an async function, or say what follows
     * with `then`.
     *
     * A value that will be there later, or the reason it never will.
     *
     * `new Promise<int>((resolve, reject) => { ... })` makes one that the function settles when it
     * can; `Promise.resolve(5)` one that is settled already. Settled once: a second resolve or reject
     * is ignored.
     *
     * @example
     * const world = await loadWorld("spawn");
     * fetch(url).then(r => r.json()).then(data => show(data)).catch(e => report(e));
     */
    public class Promise<T> implements PromiseLike
    {
        /** Runs at once, given what settles the promise: `resolve(value)` or `reject(error)`. */
        public type Executor = (resolve: Action<T>, reject: Action<Exception>) => void;

        // 0 pending, 1 fulfilled, 2 rejected
        private state = 0;
        private value: T;
        private reason: Exception;
        private reactions: List<Action>;
        // Whether something will ever hear of a rejection: one nobody hears of is reported.
        private handled = false;

        /**
         * Runs the executor here and now; what it throws rejects.
         *
         * @param executor Settles it, now or later.
         * @example
         * const done = new Promise<int>((resolve, reject) => { setTimeout(() => resolve(42), 100); });
         */
        public Promise(executor: Executor)
        {
            try
            {
                executor(v => { self.fulfil(v); }, e => { self.fail(e); });
            }
            catch (Exception e)
            {
                self.fail(e);
            }
        }

        // A pending one, settled by whoever made it (an async function, `then`, the statics below).
        internal Promise() { }

        // ---- reading it, later -------------------------------------------------------------------

        /**
         * What to make of the value. What `onFulfilled` returns is the next promise's value; what it
         * throws, that promise's rejection. A rejection passes through to the next promise untouched.
         *
         * @param onFulfilled What to make of the value.
         * @returns A promise of what it returns.
         * @example
         * load().then(data => data.count)
         */
        public function then<R>(onFulfilled: Func<T, R>): Promise<R>
        {
            const next = new Promise<R>();
            self.whenSettled(() => {
                if (self.state == 2) { next.fail(self.reason); return; }
                try { next.fulfil(onFulfilled(self.value)); } catch (Exception e) { next.fail(e); }
            });
            return next;
        }

        /**
         * What to do with the value, giving nothing back: the next promise settles, with no value, once it ran.
         *
         * @param onFulfilled What to do with the value.
         * @returns A promise that settles once it ran.
         * @example
         * load().then(data => Debug.log(data))
         */
        public function then(onFulfilled: Action<T>): Promise
        {
            const next = new Promise();
            self.whenSettled(() => {
                if (self.state == 2) { next.fail(self.reason); return; }
                try { onFulfilled(self.value); next.settle(null); } catch (Exception e) { next.fail(e); }
            });
            return next;
        }

        /**
         * What to make of the value, when that is waited for: the next promise settles as the one
         * `onFulfilled` returns does (`load().then(async data => await save(data))`).
         *
         * @param onFulfilled What to make of the value, a promise of it.
         * @returns A promise of what that promise holds.
         */
        public function then<R>(onFulfilled: Func<T, Promise<R>>): Promise<R>
        {
            const next = new Promise<R>();
            self.whenSettled(() => {
                if (self.state == 2) { next.fail(self.reason); return; }
                try
                {
                    const inner = onFulfilled(self.value);
                    inner.whenSettled(() => { if (inner.state == 2) { next.fail(inner.reason); } else { next.fulfil(inner.value); } });
                }
                catch (Exception e) { next.fail(e); }
            });
            return next;
        }

        /**
         * The same, and what to make of a rejection: its answer fulfils the next promise.
         *
         * @param onFulfilled What to make of the value.
         * @param onRejected What to make of a rejection.
         * @returns A promise of what either returns.
         */
        public function then<R>(onFulfilled: Func<T, R>, onRejected: Func<Exception, R>): Promise<R>
        {
            const next = new Promise<R>();
            self.whenSettled(() => {
                try
                {
                    if (self.state == 2) { next.fulfil(onRejected(self.reason)); }
                    else { next.fulfil(onFulfilled(self.value)); }
                }
                catch (Exception e) { next.fail(e); }
            });
            return next;
        }

        /**
         * A rejection turned back into a value; a value passes through.
         *
         * @param onRejected What to make of a rejection.
         * @returns A promise of the value or that.
         * @example
         * load().catch(e => fallback)
         */
        public function catch(onRejected: Func<Exception, T>): Promise<T>
        {
            const next = new Promise<T>();
            self.whenSettled(() => {
                if (self.state == 1) { next.fulfil(self.value); return; }
                try { next.fulfil(onRejected(self.reason)); } catch (Exception e) { next.fail(e); }
            });
            return next;
        }

        /**
         * Runs either way, and passes on what came: the value, or the rejection (or what it threw).
         *
         * @param onFinally What runs either way.
         * @returns A promise of the same outcome.
         */
        public function finally(onFinally: Action): Promise<T>
        {
            const next = new Promise<T>();
            self.whenSettled(() => {
                try { onFinally(); } catch (Exception e) { next.fail(e); return; }
                if (self.state == 1) { next.fulfil(self.value); } else { next.fail(self.reason); }
            });
            return next;
        }

        // ---- PromiseLike ---------------------------------------------------------------------------

        /**
         * Runs one of the two, from the loop, once it has settled. What `await` uses; `then` is for apps.
         *
         * @param onValue Hears the value.
         * @param onError Hears the rejection.
         */
        public function subscribe(onValue: Action<any>, onError: Action<Exception>)
        {
            self.whenSettled(() => {
                if (self.state == 1) { onValue(self.value); } else { onError(self.reason); }
            });
        }

        /**
         * Fulfils it. Not for apps: an async function's `return` and the executor's `resolve` do.
         *
         * @param value Its value.
         */
        public function settle(value: any) { self.fulfil((T)value); }

        /**
         * @returns Whether it has settled, either way.
         */
        public function settled(): bool { return self.state != 0; }

        /**
         * @returns The value, or its rejection thrown; null while pending.
         */
        public function outcome(): any
        {
            if (self.state == 2) { self.handled = true; throw self.reason; }
            return self.state == 1 ? self.value : null;
        }

        /**
         * Rejects it. Not for apps: the executor's `reject` does.
         *
         * @param reason Why.
         */
        public function fail(reason: Exception)
        {
            if (self.state != 0) { return; }
            self.reason = reason ?? new Exception("rejected");
            self.state = 2;
            if (!self.handled) { EventLoop.rejected(() => self.unhandled() ? self.reason : null); }
            self.flush();
        }

        // ---- settling ------------------------------------------------------------------------------

        internal function fulfil(value: T)
        {
            if (self.state != 0) { return; }
            self.value = value;
            self.state = 1;
            self.flush();
        }

        // Whether it has settled with a rejection nobody heard of: what the loop asks before reporting.
        internal function unhandled(): bool { return self.state == 2 && !self.handled; }

        internal function failure(): Exception { return self.reason; }

        // A reaction runs from the loop, never here: `then` on a settled promise still waits its turn,
        // so code after the `then` always runs first.
        private function whenSettled(job: Action)
        {
            self.handled = true;
            if (self.state == 0)
            {
                if (self.reactions == null) { self.reactions = new List<Action>(); }
                self.reactions.add(job);
                return;
            }
            EventLoop.enqueue(job);
        }

        private function flush()
        {
            if (self.reactions == null) { return; }
            foreach (const job in self.reactions) { EventLoop.enqueue(job); }
            self.reactions = null;
        }
    }

    /**
     * A promise with no value (`Promise<void>`), and where the statics live: `Promise.resolve(5)`, `Promise.all([a,
     * b])`.
     *
     * A promise with no value: what an `async function f(): Promise<void>` hands back (`Promise<void>`
     * is this), and where the statics live - `Promise.resolve(5)`, `Promise.all([a, b])`.
     */
    public class Promise extends Promise<any>
    {
        /** Runs at once, given what settles the promise: `resolve()` or `reject(error)`. */
        public type Done = (resolve: Action, reject: Action<Exception>) => void;

        /**
         * @param executor Settles it, now or later.
         * @example
         * await new Promise((resolve, reject) => { setTimeout(resolve, 500); });
         */
        public Promise(executor: Done)
        {
            super();
            try
            {
                executor(() => { self.settle(null); }, e => { self.fail(e); });
            }
            catch (Exception e)
            {
                self.fail(e);
            }
        }

        internal Promise() { super(); }

        /**
         * Runs one of the two, from the loop, once it has settled. What `await` uses; `then` is for apps.
         *
         * @param onValue Hears the value.
         * @param onError Hears the rejection.
         */
        public function subscribe(onValue: Action<any>, onError: Action<Exception>) { super.subscribe(onValue, onError); }

        /**
         * Fulfils it. Not for apps: an async function's `return` and the executor's `resolve` do.
         *
         * @param value Its value.
         */
        public function settle(value: any) { self.fulfil(value); }

        /**
         * Rejects it. Not for apps: the executor's `reject` does.
         *
         * @param reason Why.
         */
        public function fail(reason: Exception) { super.fail(reason); }

        /**
         * @returns Whether it has settled, either way.
         */
        public function settled(): bool { return super.settled(); }

        /**
         * @returns The value, or its rejection thrown; null while pending.
         */
        public function outcome(): any { return super.outcome(); }

        /**
         * A promise settled already, with this value.
         *
         * @param value Its value.
         * @returns The promise.
         */
        public static function resolve<T>(value: T): Promise<T>
        {
            const made = new Promise<T>();
            made.fulfil(value);
            return made;
        }

        /**
         * A promise with no value, settled already.
         *
         * @returns The promise.
         */
        public static function resolve(): Promise
        {
            const made = new Promise();
            made.settle(null);
            return made;
        }

        /**
         * A promise rejected already: `Promise.reject<int>(new Exception("no"))`.
         *
         * @param reason Why.
         * @returns The promise.
         */
        public static function reject<T>(reason: Exception): Promise<T>
        {
            const made = new Promise<T>();
            made.fail(reason);
            return made;
        }

        /**
         * A promise with no value, rejected already.
         *
         * @param reason Why.
         * @returns The promise.
         */
        public static function reject(reason: Exception): Promise
        {
            const made = new Promise();
            made.fail(reason);
            return made;
        }

        /**
         * Every value, in the order given, once all of them are there; the first rejection otherwise.
         *
         * @param promises Them.
         * @returns A promise of every value.
         * @example
         * const [a, b] = await Promise.all([loadA(), loadB()]);
         */
        public static function all<T>(promises: Promise<T>[]): Promise<T[]>
        {
            const made = new Promise<T[]>();
            const values = new T[promises.length];
            let left = promises.length;
            if (left == 0) { made.fulfil(values); return made; }
            for (let i = 0; i < promises.length; i++)
            {
                promises[i].subscribe(v => {
                    values[i] = (T)v;
                    left--;
                    if (left == 0) { made.fulfil(values); }
                }, e => { made.fail(e); });
            }
            return made;
        }

        /**
         * The first to settle, whichever way it settles.
         *
         * @param promises Them.
         * @returns A promise of the first outcome.
         */
        public static function race<T>(promises: Promise<T>[]): Promise<T>
        {
            const made = new Promise<T>();
            foreach (const promise in promises)
            {
                promise.subscribe(v => { made.settle(v); }, e => { made.fail(e); });
            }
            return made;
        }

        /**
         * Settles after this long, with nothing: `await Promise.delay(500);`. The same as
         * `new Promise(resolve => setTimeout(resolve, 500))`.
         *
         * @param milliseconds How long.
         * @returns The promise.
         */
        public static function delay(milliseconds: int): Promise
        {
            const made = new Promise();
            setTimeout(() => { made.settle(null); }, milliseconds);
            return made;
        }
    }

    // ---- the loop -----------------------------------------------------------------------------------

    /**
     * Runs `job` from the loop, after what is running now and before any timer.
     *
     * @param job What runs.
     */
    public function queueMicrotask(job: Action) { EventLoop.enqueue(job); }

    /**
     * Runs `job` once, at least this long from now (0: on the next turn of the loop). An id for
     * `clearTimeout`.
     *
     * @param job What runs.
     * @param milliseconds How long (0).
     * @returns Its id.
     * @example
     * const id = setTimeout(() => toast.hide(), 3000);
     */
    public function setTimeout(job: Action, milliseconds = 0): int { return EventLoop.timer(job, milliseconds, false); }

    /**
     * Runs `job` every so often until `clearInterval`.
     *
     * @param job What runs.
     * @param milliseconds How often.
     * @returns Its id.
     * @example
     * const id = setInterval(tick, 1000);
     * clearInterval(id);
     */
    public function setInterval(job: Action, milliseconds: int): int { return EventLoop.timer(job, milliseconds, true); }

    /**
     * Cancels a timeout not yet run.
     *
     * @param id What setTimeout gave.
     */
    public function clearTimeout(id: int) { EventLoop.clear(id); }

    /**
     * Stops an interval.
     *
     * @param id What setInterval gave.
     */
    public function clearInterval(id: int) { EventLoop.clear(id); }

    internal class Timer
    {
        /** Its id. */
        public id: int;

        /** What it runs. */
        public job: Action;

        /** When, on the loop's clock. */
        public due: long;

        /** How often, for an interval. */
        public every: int;

        /** Whether it is an interval. */
        public repeats: bool;
    }

    /**
     * The script's one loop. Not for apps: setTimeout, promises and async functions use it.
     *
     * The script's one loop: microtasks (what promises run), then timers, each followed by the
     * microtasks it made. The host calls `drain` after every call into the script and `tick` once a
     * frame; nothing else ever runs script code.
     */
    public static class EventLoop
    {
        private static jobs = new Queue<Action>();
        private static timers = new List<Timer>();
        private static watches = new List<Func<bool>>();
        private static rejections = new List<Func<Exception>>();
        private static nextId = 1;
        private static draining = false;

        /**
         * Queues a microtask.
         *
         * @param job What runs.
         */
        public static function enqueue(job: Action)
        {
            if (EventLoop.jobs.count() == 0) { EventLoop.wake(); }
            EventLoop.jobs.enqueue(job);
        }

        /** Runs every microtask, the ones they queue too, then reports a rejection nobody handled. */
        public static function drain()
        {
            if (EventLoop.draining) { return; }
            EventLoop.draining = true;
            while (EventLoop.jobs.count() > 0)
            {
                const job = EventLoop.jobs.dequeue();
                try { job(); }
                catch (Exception e) { Debug.exception(e); }
            }
            EventLoop.draining = false;

            if (EventLoop.rejections.count() > 0)
            {
                const seen = EventLoop.rejections;
                EventLoop.rejections = new List<Func<Exception>>();
                foreach (const unheard in seen)
                {
                    const reason = unheard();
                    if (reason != null) { Debug.error("unhandled promise rejection: " + reason.toString()); }
                }
            }
        }

        /**
         * One turn: microtasks, then every timer that is due (each followed by its microtasks). How
         * many milliseconds until the next timer, or -1 when none is waiting - a host with nothing else
         * to do may sleep that long.
         *
         * @returns Milliseconds until the next timer, or -1.
         */
        public static function tick(): long
        {
            EventLoop.drain();
            const now = Platform.unixMilliseconds();
            let due = new List<Timer>();
            foreach (const timer in EventLoop.timers)
            {
                if (timer.due <= now) { due.add(timer); }
            }
            foreach (const timer in due)
            {
                if (EventLoop.timers.indexOf(timer) < 0) { continue; }
                if (timer.repeats) { timer.due = now + timer.every; } else { EventLoop.timers.remove(timer); }
                try { timer.job(); }
                catch (Exception e) { Debug.exception(e); }
                EventLoop.drain();
            }

            // What the engine is doing for the script (a fetch): each asked whether it is done
            if (EventLoop.watches.count() > 0)
            {
                const asked = EventLoop.watches;
                EventLoop.watches = new List<Func<bool>>();
                foreach (const done in asked)
                {
                    let finished = true;
                    try { finished = done(); }
                    catch (Exception e) { Debug.exception(e); }
                    if (!finished) { EventLoop.watches.add(done); }
                    EventLoop.drain();
                }
            }

            // Something still out: asked again soon
            const soon: long = EventLoop.watches.count() > 0 ? 5 : -1;
            if (EventLoop.timers.count() == 0) { return soon; }
            let next = EventLoop.timers.get(0).due;
            foreach (const timer in EventLoop.timers)
            {
                if (timer.due < next) { next = timer.due; }
            }
            let wait = next - Platform.unixMilliseconds();
            if (wait < 0) { wait = 0; }
            return soon >= 0 && soon < wait ? soon : wait;
        }

        /**
         * Whether a value is settled: a promise that has, or anything that is no promise. What a host
         * waiting on a promise the script gave it asks.
         *
         * @param value Anything.
         * @returns Whether it is settled.
         */
        public static function settled(value: any): bool { return !(value is PromiseLike promise) || promise.settled(); }

        /**
         * What a value comes to: a promise's value (its rejection thrown), or the value itself.
         *
         * @param value Anything.
         * @returns What it comes to.
         */
        public static function outcome(value: any): any
        {
            if (value is PromiseLike promise) { return promise.outcome(); }
            return value;
        }

        /**
         * Whether anything is still to come: a microtask or a timer.
         *
         * @returns Whether.
         */
        public static function pending(): bool
        {
            return EventLoop.jobs.count() > 0 || EventLoop.timers.count() > 0 || EventLoop.watches.count() > 0;
        }

        /**
         * Asks `done` each turn of the loop until it answers true: how work the engine does for the
         * script (a fetch) comes back to it. `done` settles what it has to, then says it is finished.
         *
         * @param done Settles what it has to; returns whether it is finished.
         */
        public static function watch(done: Func<bool>)
        {
            EventLoop.watches.add(done);
            EventLoop.wake();
        }

        internal static function timer(job: Action, milliseconds: int, repeats: bool): int
        {
            const timer = new Timer();
            timer.id = EventLoop.nextId++;
            timer.job = job;
            timer.every = milliseconds < 1 && repeats ? 1 : milliseconds;
            timer.due = Platform.unixMilliseconds() + (milliseconds < 0 ? 0 : milliseconds);
            timer.repeats = repeats;
            EventLoop.timers.add(timer);
            EventLoop.wake();
            return timer.id;
        }

        internal static function clear(id: int)
        {
            for (let i = 0; i < EventLoop.timers.count(); i++)
            {
                if (EventLoop.timers.get(i).id == id) { EventLoop.timers.removeAt(i); return; }
            }
        }

        // A rejection to report once the loop has drained, unless something heard of it by then: `unheard`
        // gives its reason while nobody has, null once something has. (A function rather than the promise,
        // because a Promise<int> is not a Promise<any> to ask.)
        internal static function rejected(unheard: Func<Exception>)
        {
            EventLoop.rejections.add(unheard);
            EventLoop.wake();
        }

        // Tells the host there is something to drain once the call it made returns.
        private extern static function wake();
    }

    // ---- what an async function becomes -------------------------------------------------------------

    /**
     * The body of an async function, cut at its awaits: `step` runs it from where it last stopped.
     * The compiler writes these; nothing else should.
     */
    public interface AsyncBody
    {
        function step(run: AsyncRun);
    }

    /**
     * Not for apps: the compiler writes what uses it.
     *
     * One call of an async function. It holds the promise the caller was given, runs the body until it awaits, and runs
     * it again when what it awaited settles.
     */
    public final class AsyncRun
    {
        private body: AsyncBody;
        private promise: PromiseLike;
        private sent: any;
        private thrown: Exception;

        private AsyncRun(body: AsyncBody, promise: PromiseLike)
        {
            self.body = body;
            self.promise = promise;
        }

        /**
         * The call itself: the body runs now, up to its first await.
         *
         * @param body The body.
         * @returns The caller's promise.
         */
        public static function start<T>(body: AsyncBody): Promise<T>
        {
            const promise = new Promise<T>();
            new AsyncRun(body, promise).resume();
            return promise;
        }

        /**
         * The call of an async function with no value: the body runs now, up to its first await.
         *
         * @param body The body.
         * @returns The caller's promise.
         */
        public static function startVoid(body: AsyncBody): Promise
        {
            const promise = new Promise();
            new AsyncRun(body, promise).resume();
            return promise;
        }

        /**
         * What an `await` of an `any` waits for: the promise it holds, or one settled with it already.
         *
         * @param value What is awaited.
         * @returns What to wait for.
         */
        public static function awaited(value: any): PromiseLike
        {
            if (value is PromiseLike promise) { return promise; }
            const made = new Promise();
            made.settle(value);
            return made;
        }

        /**
         * An `await`: the body has stopped, and goes on once this settles.
         *
         * @param awaited What it waits for.
         */
        public function suspend(awaited: PromiseLike)
        {
            awaited.subscribe(v => { self.sent = v; self.resume(); }, e => { self.thrown = e; self.resume(); });
        }

        /**
         * What the `await` the body went on from gives: the value, or the rejection thrown there.
         *
         * @returns The value.
         */
        public function resumed(): any
        {
            if (self.thrown != null)
            {
                const e = self.thrown;
                self.thrown = null;
                throw e;
            }
            const v = self.sent;
            self.sent = null;
            return v;
        }

        /**
         * A `return`: the caller's promise has its value.
         *
         * @param value The value.
         */
        public function finish(value: any) { self.promise.settle(value); }

        private function resume()
        {
            try { self.body.step(self); }
            catch (Exception e) { self.promise.fail(e); }
        }
    }
}
