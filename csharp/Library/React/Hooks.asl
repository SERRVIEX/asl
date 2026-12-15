module React
{
    import { List } from System.Collections;
    import { Promise, setTimeout } from System;

    // ---- HOOKS: camelCase, and `use` first --------------------------------------------------------
    //
    // A hook is named `use...` (`useState`, `useStore`), where any other function is plain camelCase
    // (`remember`, `keep`).
    //
    // WHY. A hook is not an ordinary method: it may only be called from a component's body, it may
    // never be called conditionally, and its position in the call order IS its identity. They all
    // live on `Hooks` and are always called through it (`Hooks.remember(0)`), so the class name is
    // what marks a call as one that obeys that rule.
    //
    // The prefix is also what makes the rule CHECKABLE: "a name beginning `use` may only appear at
    // the top of a component body" is a rule a tool can enforce, and the convention that carries it
    // is worth more than the consistency it costs.

    // ---- what a hook stores --------------------------------------------------------------------

    /**
     * One hook's storage in a fiber. A fiber's hooks are a list of these, each hook reading back the cell it put there.
     *
     * Typed cells rather than a list of `any`: a value keeps its type all the way through, so a `State<int>` cannot be read back as a `State<string>` by a miscount.
     */
    public class Slot
    {
        /** What the slot owes when its fiber leaves the tree. Only effects have anything to give back. */
        public virtual function release() { }
    }

    // ---- state ---------------------------------------------------------------------------------

    /**
     * A piece of state: what `useState` gives. The same object every render, so a handler that captured it last render still writes the right component.
     *
     * @example
     * const count = useState(0);
     * count.value;              // read
     * count.set(1);             // write
     * count.set(c => c + 1);    // from what it is now
     */
    public class State<T> extends Slot
    {
        /** The value now. */
        public value: T;
        private owner: Fiber;

        /**
         * @param owner The fiber it belongs to.
         * @param initial Its first value.
         */
        public State(owner: Fiber, initial: T) { self.owner = owner; self.value = initial; }

        /** Works out the next value from the current one. */
        public type Updater = (current: T) => T;

        /**
         * Writes the value worked out from the current one, and renders the component again (unless it is the same).
         *
         * @param change The current value to the next one: `c => c + 1`.
         */
        public function set(change: Updater) { self.set(change(self.value)); }

        /**
         * Writes the value and renders the component again, unless nothing changed: the same number, the same text, the same object (to change an object, give a new one).
         *
         * @param next The new value.
         */
        public function set(next: T)
        {
            const now = next;
            const was = self.value;
            if (now == null ? was == null : now.equals(was)) { return; }
            self.value = next;
            self.owner.invalidate();
        }
    }

    /**
     * A box kept across renders that renders nothing when written: what `useRef` gives. For what a render reads but must never be caused by (a timer's id, a DOM-like handle, the last value seen).
     *
     * @example
     * const timer = useRef(0);
     * timer.value = setInterval(tick, 1000);
     */
    public class Ref<T> extends Slot
    {
        /** What it holds. */
        public value: T;
        /** @param initial What it holds first. */
        public Ref(initial: T) { self.value = initial; }
    }

    /** `useMemo`'s and `useCallback`'s cell: a value and the dependencies it was made for. */
    public class Memo<T> extends Slot
    {
        /** The value kept. */
        public value: T;
        /** The dependencies it was made for. */
        public deps: any[];
        /** Whether it has been made once. */
        public primed: bool;
    }

    /**
     * State behind a reducer: what `useReducer` gives. Read like State; written only by saying what happened (`dispatch`), the reducer working out the rest.
     *
     * @example
     * const cart = useReducer((s: Cart, a: CartAction) => a.kind == "add" ? s.with(a.item) : s, empty);
     * cart.dispatch({ kind: "add", item });
     */
    public class Reduced<TState, TAction> extends Slot
    {
        /** The state now. */
        public value: TState;
        private owner: Fiber;
        private reduce: Reducer<TState, TAction>;

        /**
         * @param owner The fiber it belongs to.
         * @param initial The first state.
         * @param reduce Works out the next state from the state and an action.
         */
        public Reduced(owner: Fiber, initial: TState, reduce: Reducer<TState, TAction>)
        {
            self.owner = owner;
            self.value = initial;
            self.reduce = reduce;
        }

        /**
         * The reducer of this render (it may have closed over this render's props).
         *
         * @param reduce The reducer.
         */
        public function retarget(reduce: Reducer<TState, TAction>) { self.reduce = reduce; }

        /**
         * Says what happened: the reducer works out the next state, and the component renders again when it changed.
         *
         * @param action What happened.
         */
        public function dispatch(action: TAction)
        {
            self.value = self.reduce(self.value, action);
            self.owner.invalidate();
        }
    }

    /** An effect's cell: its body, its dependencies, and the cleanup its last run gave back (called before the next run and on unmount). */
    public class EffectSlot extends Slot
    {
        /** The dependencies of its last run. */
        public deps: any[];
        /** Whether it has run once. */
        public primed: bool;
        /** What it runs. */
        public body: ScopedEffect;
        /** The cleanup its last run gave back, or null. */
        public undo: Cleanup;

        /** When it runs after a commit: insertion effects first, then layout effects, then the passive ones (useEffect), as React's. */
        public phase: int;

        /** Runs its cleanup: its fiber left the tree. */
        public override function release()
        {
            if (self.undo != null) { const undo = self.undo; self.undo = null; undo(); }
        }

        /** Runs it, after the tree is committed (never during a render, so an effect that sets state cannot be a render inside a render). Its cleanup ran before. */
        public function create()
        {
            if (self.body != null) { self.undo = self.body(); }
        }
    }

    /** `useId`'s cell. */
    public class IdSlot extends Slot
    {
        /** The id. */
        public value: string;
    }

    /** `useSyncExternalStore`'s cell: the snapshot the render read, and how to read it again. */
    public class ExternalSlot<T> extends Slot
    {
        /** The value the last render read. */
        public snapshot: T;
        /** Reads the value now. */
        public read: Compute<T>;
    }

    /**
     * What `useTransition` gives: work that may wait a frame, and whether it is waiting.
     *
     * @example
     * const t = useTransition();
     * <Pressable onPress={() => t.start(() => filter.set(text))}><Text>{t.isPending ? "…" : "Go"}</Text></Pressable>
     */
    public class Transition extends Slot
    {
        /** Whether its work waits for the next frame. */
        public isPending: bool;
        private owner: Fiber;

        /** @param owner The fiber it belongs to. */
        public Transition(owner: Fiber) { self.owner = owner; }

        /**
         * Renders `isPending` first, then runs the work and renders it in the next frame.
         *
         * @param action The work: setting state.
         */
        public function start(action: Effect)
        {
            self.isPending = true;
            self.owner.invalidate();
            setTimeout(() => {
                action();
                self.isPending = false;
                self.owner.invalidate();
            }, 0);
        }
    }

    /** `useDeferredValue`'s cell: the value shown, catching up with the newest a frame later. */
    public class Deferred<T> extends Slot
    {
        /** The value shown now. */
        public shown: T;
        /** The newest value given. */
        public newest: T;
        /** Whether it has been given a value once. */
        public primed: bool;
        /** Whether the newest waits to be shown. */
        public waiting: bool;
    }

    /**
     * What `useOptimistic` gives: a state shown as if an action had already succeeded, until the real state arrives.
     *
     * @example
     * const shown = useOptimistic(messages.value, (list: List<string>, text: string) => list.with(text));
     * shown.add(text);   // shown at once; replaced when `messages` changes
     */
    public class Optimistic<T, A> extends Slot
    {
        /** The state shown: the real one with the optimistic updates over it. */
        public value: T;
        /** The real state as last passed in. */
        public base: T;
        /** Whether it has been given a state once. */
        public primed: bool;
        /** The updates shown over the real state. */
        public pending: List<A> = new List<A>();
        /** Folds an update over a state. */
        public update: Reducer<T, A>;
        private owner: Fiber;

        /** @param owner The fiber it belongs to. */
        public Optimistic(owner: Fiber) { self.owner = owner; }

        /**
         * Shows an update at once, folded over the state until the real state changes.
         *
         * @param action The update.
         */
        public function add(action: A)
        {
            self.pending.add(action);
            self.value = self.update(self.value, action);
            self.owner.invalidate();
        }
    }

    /**
     * What `useActionState` gives: state an action moves along, and whether one is running.
     *
     * @example
     * const save = useActionState(async (s: Form, f: Form) => await send(f), empty);
     * <Button title="Save" disabled={save.isPending} onPress={() => save.dispatch(form)} />
     */
    public class ActionState<TState, TPayload> extends Slot
    {
        /** The state the last action left. */
        public value: TState;
        /** Whether an async action is running. */
        public isPending: bool;
        /** The action, when it is not async. */
        public action: Reducer<TState, TPayload>;
        /** The action, when it is async. */
        public asyncAction: AsyncReducer<TState, TPayload>;
        private queue: List<TPayload> = new List<TPayload>();
        private owner: Fiber;

        /**
         * @param owner The fiber it belongs to.
         * @param initial The first state.
         */
        public ActionState(owner: Fiber, initial: TState) { self.owner = owner; self.value = initial; }

        /**
         * Runs the action on the state and this payload; actions run one after another, each from the state the last left.
         *
         * @param payload What the action gets.
         */
        public function dispatch(payload: TPayload)
        {
            if (self.asyncAction == null)
            {
                self.value = self.action(self.value, payload);
                self.owner.invalidate();
                return;
            }
            self.queue.add(payload);
            if (!self.isPending) { self.next(); }
        }

        private function next()
        {
            if (self.queue.count() == 0)
            {
                self.isPending = false;
                self.owner.invalidate();
                return;
            }
            const payload = self.queue.get(0);
            self.queue.removeAt(0);
            self.isPending = true;
            self.owner.invalidate();
            self.asyncAction(self.value, payload)
                .then<bool>(done => { self.value = done; self.next(); return true; })
                .catch(failed => { self.queue.clear(); self.isPending = false; self.owner.invalidate(); return false; });
        }
    }

    /** What an effect gives back: run before its next run and when the component leaves. */
    public type Cleanup = () => void;
    /** An effect with something to undo (a subscription, a timer): it returns its cleanup. */
    public type ScopedEffect = () => Cleanup;
    /** An effect, or any function of nothing. */
    public type Effect = () => void;
    /** Works out a value. */
    public type Compute<T> = () => T;
    /** The next state from the state and what happened. */
    public type Reducer<TState, TAction> = (state: TState, action: TAction) => TState;
    /** The next state from the state and what happened, later. */
    public type AsyncReducer<TState, TAction> = (state: TState, action: TAction) => Promise<TState>;
    /** Subscribes to an outside store: calls `onStoreChange` when it changes, and gives back what unsubscribes. */
    public type Subscribe = (onStoreChange: Effect) => Cleanup;

    // ---- the dispatcher ------------------------------------------------------------------------

    /**
     * The hooks (`import { useState, useEffect } from React.Hooks;`), and how they find the component they belong to.
     *
     * A hook is called as a plain function, so the renderer says first whose render it is (`begin`): that is why hooks are called from a render and in the same order every time.
     */
    public class Hooks
    {
        private static _current: Fiber;
        private static cursor: int;

        /** Effects that put things in place (styles) run first after a commit. */
        public const insertionPhase: int = 0;
        /** Layout effects run second: measuring what was drawn. */
        public const layoutPhase: int = 1;
        /** Passive effects (useEffect) run last. */
        public const passivePhase: int = 2;
        private static pending: List<EffectSlot>[] = [new List<EffectSlot>(), new List<EffectSlot>(), new List<EffectSlot>()];

        // useId's count: every id this program hands out is new
        private static nextId: int = 0;

        /**
         * The reconciler starts a component's render: its hooks are this fiber's. Not for apps.
         *
         * @param fiber The fiber rendering.
         */
        public static function begin(fiber: Fiber)
        {
            Hooks._current = fiber;
            Hooks.cursor = 0;
            if (fiber.contextIds != null) { fiber.contextIds.clear(); fiber.contextValues.clear(); fiber.contextFallbacks.clear(); }
        }
        /** The reconciler ends a component's render. Not for apps. */
        public static function end() { Hooks._current = null; Hooks.cursor = 0; }

        /** @returns The fiber rendering now, or null outside a render. */
        public static function current(): Fiber { return Hooks._current; }
        /** @returns Whether a component is rendering now. */
        public static function rendering(): bool { return Hooks._current != null; }

        /**
         * Where each phase's queue stands, so a component's effects run after its children's. Not for apps.
         *
         * @returns The marks.
         */
        public static function mark(): int[]
        {
            return [Hooks.pending[0].count(), Hooks.pending[1].count(), Hooks.pending[2].count()];
        }

        /**
         * Takes what was queued since the marks. Not for apps.
         *
         * @param from The marks.
         * @returns Each phase's effects taken; null when there were none (most components have no effect).
         */
        public static function cut(from: int[]): List<EffectSlot>[]
        {
            let taken: List<EffectSlot>[] = null;
            for (let phase = 0; phase < 3; phase++)
            {
                const queue = Hooks.pending[phase];
                const at = from[phase];
                if (queue.count() <= at) { continue; }
                if (taken == null) { taken = [new List<EffectSlot>(), new List<EffectSlot>(), new List<EffectSlot>()]; }
                for (let i = at; i < queue.count(); i++) { taken[phase].add(queue.get(i)); }
                while (queue.count() > at) { queue.removeAt(queue.count() - 1); }
            }
            return taken;
        }

        /**
         * Puts back what was taken, after what came since. Not for apps.
         *
         * @param taken Each phase's effects.
         */
        public static function append(taken: List<EffectSlot>[])
        {
            if (taken == null) { return; }
            for (let phase = 0; phase < 3; phase++) { foreach (const cell in taken[phase]) { Hooks.pending[phase].add(cell); } }
        }

        /**
         * Takes a phase's queue after a commit. Not for apps.
         *
         * @param phase The phase.
         * @returns Its effects, in order.
         */
        public static function drain(phase: int): List<EffectSlot>
        {
            const due = Hooks.pending[phase];
            Hooks.pending[phase] = new List<EffectSlot>();
            return due;
        }

        private static function take(): int { const at = Hooks.cursor; Hooks.cursor = at + 1; return at; }

        private static function owner(): Fiber
        {
            if (Hooks._current == null)
            {
                throw new HookOutsideRenderException("a hook was called outside a component's render");
            }
            return Hooks._current;
        }

        // ---- the hooks -------------------------------------------------------------------------

        /**
         * State that survives renders (what `useState` is). The first call makes it; later calls find it and ignore `initial`, which is still worked out each render: pass a cheap value, or use `useMemo`.
         *
         * @param initial The first value.
         * @returns The state.
         */
        public static function remember<T>(initial: T): State<T>
        {
            const owner = Hooks.owner();
            const at = Hooks.take();
            const found = owner.slotAt(at);
            if (found == null)
            {
                const made = new State<T>(owner, initial);
                owner.putSlot(at, made);
                return made;
            }
            return (State<T>)found;
        }

        /**
         * A box that renders nothing when written (what `useRef` is).
         *
         * @param initial What it holds first.
         * @returns The box.
         */
        public static function keep<T>(initial: T): Ref<T>
        {
            const owner = Hooks.owner();
            const at = Hooks.take();
            const found = owner.slotAt(at);
            if (found == null)
            {
                const made = new Ref<T>(initial);
                owner.putSlot(at, made);
                return made;
            }
            return (Ref<T>)found;
        }

        /**
         * A value worked out again only when a dependency changed (what `useMemo` is): numbers and text compared by value, anything else by being the same object.
         *
         * @param compute Works it out.
         * @param deps What it depends on.
         * @returns The value.
         */
        public static function cache<T>(compute: Compute<T>, deps: any[]): T
        {
            const owner = Hooks.owner();
            const at = Hooks.take();
            const found = owner.slotAt(at);
            let cell: Memo<T> = null;
            if (found == null) { cell = new Memo<T>(); owner.putSlot(at, cell); }
            else { cell = (Memo<T>)found; }
            if (!cell.primed || !Hooks.same(cell.deps, deps))
            {
                cell.primed = true;
                cell.deps = deps;
                cell.value = compute();
            }
            return cell.value;
        }

        /**
         * Work done because of a render, after the commit, and again when the dependencies change.
         *
         * @param body The work.
         * @param deps What it depends on; null every render, [] once.
         */
        public static function afterRender(body: Effect, deps: any[])
        {
            // The plain form in terms of the scoped one, so there is one implementation. The closure
            // is what adapts "returns nothing" to "returns a cleanup".
            Hooks.whileMounted(() => { body(); return null; }, deps);
        }

        /**
         * An effect with something to undo: its returned cleanup runs before the next run and when the component leaves.
         *
         * @param body The work, returning its cleanup.
         * @param deps What it depends on.
         */
        public static function whileMounted(body: ScopedEffect, deps: any[]) { Hooks.effect(Hooks.passivePhase, body, deps); }

        // An effect of a phase: useInsertionEffect, useLayoutEffect, useEffect
        private static function effect(phase: int, body: ScopedEffect, deps: any[])
        {
            const owner = Hooks.owner();
            const at = Hooks.take();
            const found = owner.slotAt(at);
            let cell: EffectSlot = null;
            if (found == null) { cell = new EffectSlot(); owner.putSlot(at, cell); }
            else { cell = (EffectSlot)found; }

            // The body is replaced every render even when the deps did not change, because it closed
            // over this render's values and the old one would run with last render's.
            cell.body = body;
            cell.phase = phase;
            if (!cell.primed || deps == null || !Hooks.same(cell.deps, deps))
            {
                cell.primed = true;
                cell.deps = deps;
                Hooks.pending[phase].add(cell);
            }
        }

        /**
         * A function kept the same while its dependencies hold (what `useCallback` is): a new closure each render would be a changed prop to what it is given to.
         *
         * @param callback The function.
         * @param deps What it depends on.
         * @returns The function kept.
         */
        public static function stable<T>(callback: T, deps: any[]): T { return Hooks.held<T>(callback, deps); }

        /**
         * Whether two dependency lists are the same: item by item, numbers and text by value, anything else by being the same object. None given (null) is never the same.
         *
         * @param was The last list.
         * @param now This render's.
         * @returns Whether they are the same.
         */
        public static function same(was: any[], now: any[]): bool
        {
            if (was == null || now == null || was.length != now.length) { return false; }
            for (let i = 0; i < now.length; i++)
            {
                const a = was[i];
                const b = now[i];
                if (a != b) { return false; }
            }
            return true;
        }

        // ---- the hooks ------------------------------------------------------------------------
        //
        // Dependencies: none runs every render, `[]` once, `[a, b]` whenever one of
        // them changed since the last render - any values: numbers, text, objects, lists, functions
        // (an object is the same while it is the same object, as `Object.is` says).

        /**
         * A piece of state that survives renders; setting it renders the component again. React's `[count, setCount]` is an object here.
         *
         * @param initial The first value (ignored after the first render).
         * @returns The state: `.value` to read, `.set(v)` or `.set(prev => next)` to write.
         * @example
         * const count = useState(0);
         * <Pressable onPress={() => count.set(c => c + 1)}><Text>{count.value}</Text></Pressable>
         */
        public static function useState<T>(initial: T): State<T> { return Hooks.remember<T>(initial); }

        /**
         * A box kept across renders that renders nothing when written.
         *
         * @param initial What it holds first.
         * @returns The box: `.value`.
         * @example
         * const view = useRef<CameraViewRef>(null);
         */
        public static function useRef<T>(initial: T): Ref<T> { return Hooks.keep<T>(initial); }

        /**
         * A value worked out again only when a dependency changed.
         *
         * @param compute Works it out.
         * @param deps What it depends on: `[]` once, `[a, b]` when either changed.
         * @returns The value.
         * @example
         * const total = useMemo(() => items.sum(i => i.price), [items]);
         */
        public static function useMemo<T>(compute: Compute<T>, deps: any[]): T { return Hooks.cache<T>(compute, deps); }

        /**
         * A function kept the same while its dependencies hold, so what it is given to does not render again.
         *
         * @param callback The function.
         * @param deps What it depends on.
         * @returns The function kept.
         * @example
         * const add = useCallback(() => count.set(c => c + 1), []);
         */
        public static function useCallback<T>(callback: T, deps: any[]): T { return Hooks.held<T>(callback, deps); }
        /**
         * A handler (Events.HandlerOf) kept the same while its dependencies hold.
         *
         * @param callback The handler.
         * @param deps What it depends on.
         * @returns The handler kept.
         */
        public static function useCallback(callback: Events.HandlerOf, deps: any[]): Events.HandlerOf { return Hooks.held<Events.HandlerOf>(callback, deps); }
        /**
         * A handler (Events.Handler) kept the same while its dependencies hold.
         *
         * @param callback The handler.
         * @param deps What it depends on.
         * @returns The handler kept.
         */
        public static function useCallback(callback: Events.Handler, deps: any[]): Events.Handler { return Hooks.held<Events.Handler>(callback, deps); }
        /**
         * A handler (Events.TextHandler) kept the same while its dependencies hold.
         *
         * @param callback The handler.
         * @param deps What it depends on.
         * @returns The handler kept.
         */
        public static function useCallback(callback: Events.TextHandler, deps: any[]): Events.TextHandler { return Hooks.held<Events.TextHandler>(callback, deps); }
        /**
         * A handler (Events.BoolHandler) kept the same while its dependencies hold.
         *
         * @param callback The handler.
         * @param deps What it depends on.
         * @returns The handler kept.
         */
        public static function useCallback(callback: Events.BoolHandler, deps: any[]): Events.BoolHandler { return Hooks.held<Events.BoolHandler>(callback, deps); }
        /**
         * A handler (Events.FloatHandler) kept the same while its dependencies hold.
         *
         * @param callback The handler.
         * @param deps What it depends on.
         * @returns The handler kept.
         */
        public static function useCallback(callback: Events.FloatHandler, deps: any[]): Events.FloatHandler { return Hooks.held<Events.FloatHandler>(callback, deps); }
        /**
         * A handler (Events.IntHandler) kept the same while its dependencies hold.
         *
         * @param callback The handler.
         * @param deps What it depends on.
         * @returns The handler kept.
         */
        public static function useCallback(callback: Events.IntHandler, deps: any[]): Events.IntHandler { return Hooks.held<Events.IntHandler>(callback, deps); }
        /**
         * A handler (Events.NumberHandler) kept the same while its dependencies hold.
         *
         * @param callback The handler.
         * @param deps What it depends on.
         * @returns The handler kept.
         */
        public static function useCallback(callback: Events.NumberHandler, deps: any[]): Events.NumberHandler { return Hooks.held<Events.NumberHandler>(callback, deps); }
        /**
         * A handler (Events.VectorHandler) kept the same while its dependencies hold.
         *
         * @param callback The handler.
         * @param deps What it depends on.
         * @returns The handler kept.
         */
        public static function useCallback(callback: Events.VectorHandler, deps: any[]): Events.VectorHandler { return Hooks.held<Events.VectorHandler>(callback, deps); }

        /**
         * Runs after every render, once it is on screen.
         *
         * @param body The work.
         */
        public static function useEffect(body: Effect) { Hooks.afterRender(body, null); }
        /**
         * Runs after the render is on screen, when a dependency changed.
         *
         * @param body The work.
         * @param deps What it depends on: `[]` once, after the first render.
         */
        public static function useEffect(body: Effect, deps: any[]) { Hooks.afterRender(body, deps); }
        /**
         * Runs after every render; its returned cleanup runs before the next run and when the component leaves.
         *
         * @param body The work, returning its cleanup.
         */
        public static function useEffect(body: ScopedEffect) { Hooks.whileMounted(body, null); }
        /**
         * Runs after the render is on screen when a dependency changed; its returned cleanup runs before the next run and when the component leaves.
         *
         * @param body The work, returning its cleanup.
         * @param deps What it depends on: `[]` once.
         * @example
         * useEffect(() => {
         *     const id = setInterval(tick, 1000);
         *     return () => { clearInterval(id); };
         * }, []);
         */
        public static function useEffect(body: ScopedEffect, deps: any[]) { Hooks.whileMounted(body, deps); }

        /**
         * As useEffect, before the passive effects: for measuring what was drawn.
         *
         * @param body The work.
         */
        public static function useLayoutEffect(body: Effect) { Hooks.effect(Hooks.layoutPhase, () => { body(); return null; }, null); }
        /**
         * As useEffect, before the passive effects.
         *
         * @param body The work.
         * @param deps What it depends on.
         */
        public static function useLayoutEffect(body: Effect, deps: any[]) { Hooks.effect(Hooks.layoutPhase, () => { body(); return null; }, deps); }
        /**
         * As useEffect, before the passive effects; with a cleanup.
         *
         * @param body The work, returning its cleanup.
         */
        public static function useLayoutEffect(body: ScopedEffect) { Hooks.effect(Hooks.layoutPhase, body, null); }
        /**
         * As useEffect, before the passive effects; with a cleanup.
         *
         * @param body The work, returning its cleanup.
         * @param deps What it depends on.
         */
        public static function useLayoutEffect(body: ScopedEffect, deps: any[]) { Hooks.effect(Hooks.layoutPhase, body, deps); }

        /**
         * Before the layout effects: for putting things (styles) in place first.
         *
         * @param body The work.
         */
        public static function useInsertionEffect(body: Effect) { Hooks.effect(Hooks.insertionPhase, () => { body(); return null; }, null); }
        /**
         * Before the layout effects.
         *
         * @param body The work.
         * @param deps What it depends on.
         */
        public static function useInsertionEffect(body: Effect, deps: any[]) { Hooks.effect(Hooks.insertionPhase, () => { body(); return null; }, deps); }
        /**
         * Before the layout effects; with a cleanup.
         *
         * @param body The work, returning its cleanup.
         */
        public static function useInsertionEffect(body: ScopedEffect) { Hooks.effect(Hooks.insertionPhase, body, null); }
        /**
         * Before the layout effects; with a cleanup.
         *
         * @param body The work, returning its cleanup.
         * @param deps What it depends on.
         */
        public static function useInsertionEffect(body: ScopedEffect, deps: any[]) { Hooks.effect(Hooks.insertionPhase, body, deps); }

        /**
         * What a parent's ref sees of this component: set in the layout phase, cleared when it leaves.
         *
         * @param ref The parent's ref (a prop).
         * @param create What it sees.
         */
        public static function useImperativeHandle<T>(ref: Ref<T>, create: Compute<T>)
        {
            Hooks.effect(Hooks.layoutPhase, () => { ref.value = create(); return () => { ref.value = null; }; }, null);
        }

        /**
         * What a parent's ref sees of this component, made again when a dependency changed.
         *
         * @param ref The parent's ref (a prop).
         * @param create What it sees.
         * @param deps What it depends on.
         */
        public static function useImperativeHandle<T>(ref: Ref<T>, create: Compute<T>, deps: any[])
        {
            Hooks.effect(Hooks.layoutPhase, () => { ref.value = create(); return () => { ref.value = null; }; }, deps);
        }

        /**
         * A label for developer tools; nothing in a running game.
         *
         * @param value The label.
         */
        public static function useDebugValue<T>(value: T) { }
        /**
         * A label for developer tools; nothing in a running game.
         *
         * @param value The value.
         * @param format Makes its label.
         */
        public static function useDebugValue<T>(value: T, format: (value: T) => string) { }

        /**
         * An id of this component, the same across its renders: for labels, never for keys.
         *
         * @returns The id.
         */
        public static function useId(): string
        {
            const owner = Hooks.owner();
            const at = Hooks.take();
            const found = owner.slotAt(at);
            if (found != null) { return ((IdSlot)found).value; }
            const made = new IdSlot();
            made.value = "«r" + Hooks.nextId + "»";
            Hooks.nextId = Hooks.nextId + 1;
            owner.putSlot(at, made);
            return made.value;
        }

        /**
         * A value kept outside React (a game system, a host's data), rendered again when its store says it changed and the snapshot differs.
         *
         * @param subscribe Subscribes to the store; returns what unsubscribes.
         * @param getSnapshot Reads the value now.
         * @returns The value.
         */
        public static function useSyncExternalStore<T>(subscribe: Subscribe, getSnapshot: Compute<T>): T
        {
            const owner = Hooks.owner();
            const at = Hooks.take();
            const found = owner.slotAt(at);
            let cell: ExternalSlot<T> = null;
            if (found == null) { cell = new ExternalSlot<T>(); owner.putSlot(at, cell); }
            else { cell = (ExternalSlot<T>)found; }
            cell.read = getSnapshot;
            cell.snapshot = getSnapshot();
            Hooks.effect(Hooks.passivePhase, () => {
                const changed: Effect = () => {
                    const next = cell.read();
                    const was: any = cell.snapshot;
                    const now: any = next;
                    if (was != now) { owner.invalidate(); }
                };
                const unsubscribe = subscribe(changed);
                changed();
                return unsubscribe;
            }, [subscribe]);
            return cell.snapshot;
        }

        /**
         * Work that may wait a frame: `isPending` renders first, then `start`'s work.
         *
         * @returns The transition.
         */
        public static function useTransition(): Transition
        {
            const owner = Hooks.owner();
            const at = Hooks.take();
            const found = owner.slotAt(at);
            if (found != null) { return (Transition)found; }
            const made = new Transition(owner);
            owner.putSlot(at, made);
            return made;
        }

        /**
         * A value that may lag a frame behind: the last one shown while a newer one waits.
         *
         * @param value The newest value.
         * @returns The value to show.
         */
        public static function useDeferredValue<T>(value: T): T { return Hooks.deferred<T>(value, value, false); }

        /**
         * A value that may lag a frame behind, `initialValue` first.
         *
         * @param value The newest value.
         * @param initialValue What the first render shows.
         * @returns The value to show.
         */
        public static function useDeferredValue<T>(value: T, initialValue: T): T { return Hooks.deferred<T>(value, initialValue, true); }

        private static function deferred<T>(value: T, initialValue: T, hasInitial: bool): T
        {
            const owner = Hooks.owner();
            const at = Hooks.take();
            const found = owner.slotAt(at);
            let cell: Deferred<T> = null;
            if (found == null) { cell = new Deferred<T>(); owner.putSlot(at, cell); }
            else { cell = (Deferred<T>)found; }
            cell.newest = value;
            if (!cell.primed)
            {
                cell.primed = true;
                cell.shown = hasInitial ? initialValue : value;
            }
            const shown: any = cell.shown;
            const newest: any = value;
            if (shown != newest && !cell.waiting)
            {
                cell.waiting = true;
                setTimeout(() => {
                    cell.waiting = false;
                    cell.shown = cell.newest;
                    owner.invalidate();
                }, 0);
            }
            return cell.shown;
        }

        /**
         * A state shown as if an action had already succeeded: `add(next)` shows `next` at once, until `state` changes.
         *
         * @param state The real state.
         * @returns The optimistic state.
         */
        public static function useOptimistic<T>(state: T): Optimistic<T, T>
        {
            return Hooks.useOptimistic<T, T>(state, (current: T, next: T) => next);
        }

        /**
         * A state shown as if an action had already succeeded: `add(action)` folds `update` over it at once, until `state` changes.
         *
         * @param state The real state.
         * @param update Folds an update over a state.
         * @returns The optimistic state.
         */
        public static function useOptimistic<T, A>(state: T, update: Reducer<T, A>): Optimistic<T, A>
        {
            const owner = Hooks.owner();
            const at = Hooks.take();
            const found = owner.slotAt(at);
            let cell: Optimistic<T, A> = null;
            if (found == null) { cell = new Optimistic<T, A>(owner); owner.putSlot(at, cell); }
            else { cell = (Optimistic<T, A>)found; }
            cell.update = update;
            const base: any = cell.base;
            const now: any = state;
            if (!cell.primed || base != now)
            {
                cell.primed = true;
                cell.base = state;
                cell.value = state;
                cell.pending.clear();
            }
            return cell;
        }

        /**
         * State an action moves along: `dispatch(payload)` runs `action(state, payload)`.
         *
         * @param action The next state from the state and a payload.
         * @param initialState The first state.
         * @returns `{ value, isPending, dispatch }`.
         */
        public static function useActionState<TState, TPayload>(action: Reducer<TState, TPayload>, initialState: TState): ActionState<TState, TPayload>
        {
            const cell = Hooks.actionCell<TState, TPayload>(initialState);
            cell.action = action;
            cell.asyncAction = null;
            return cell;
        }

        /**
         * State an async action moves along: `isPending` while it runs, actions one after another.
         *
         * @param action The next state, later, from the state and a payload.
         * @param initialState The first state.
         * @returns `{ value, isPending, dispatch }`.
         */
        public static function useActionState<TState, TPayload>(action: AsyncReducer<TState, TPayload>, initialState: TState): ActionState<TState, TPayload>
        {
            const cell = Hooks.actionCell<TState, TPayload>(initialState);
            cell.asyncAction = action;
            return cell;
        }

        private static function actionCell<TState, TPayload>(initialState: TState): ActionState<TState, TPayload>
        {
            const owner = Hooks.owner();
            const at = Hooks.take();
            const found = owner.slotAt(at);
            if (found != null) { return (ActionState<TState, TPayload>)found; }
            const made = new ActionState<TState, TPayload>(owner, initialState);
            owner.putSlot(at, made);
            return made;
        }

        /**
         * A function an effect calls that always sees this render's props and state, without being one of its dependencies.
         *
         * @param body The function.
         * @returns The same function every render, calling the newest body.
         */
        public static function useEffectEvent(body: Effect): Effect
        {
            const latest = Hooks.keep<Effect>(body);
            latest.value = body;
            const held = Hooks.keep<Effect>(null);
            if (held.value == null) { held.value = () => { latest.value(); }; }
            return held.value;
        }

        /**
         * A handler (Events.HandlerOf) an effect calls that always sees this render's values, without being one of its dependencies.
         *
         * @param body The handler.
         * @returns The same handler every render, calling the newest body.
         */
        public static function useEffectEvent(body: Events.HandlerOf): Events.HandlerOf
        {
            const latest = Hooks.keep<Events.HandlerOf>(body);
            latest.value = body;
            const held = Hooks.keep<Events.HandlerOf>(null);
            if (held.value == null) { held.value = (argument: any) => { latest.value(argument); }; }
            return held.value;
        }

        /**
         * A handler (Events.TextHandler) an effect calls that always sees this render's values, without being one of its dependencies.
         *
         * @param body The handler.
         * @returns The same handler every render, calling the newest body.
         */
        public static function useEffectEvent(body: Events.TextHandler): Events.TextHandler
        {
            const latest = Hooks.keep<Events.TextHandler>(body);
            latest.value = body;
            const held = Hooks.keep<Events.TextHandler>(null);
            if (held.value == null) { held.value = (text: string) => { latest.value(text); }; }
            return held.value;
        }

        /**
         * A handler (Events.BoolHandler) an effect calls that always sees this render's values, without being one of its dependencies.
         *
         * @param body The handler.
         * @returns The same handler every render, calling the newest body.
         */
        public static function useEffectEvent(body: Events.BoolHandler): Events.BoolHandler
        {
            const latest = Hooks.keep<Events.BoolHandler>(body);
            latest.value = body;
            const held = Hooks.keep<Events.BoolHandler>(null);
            if (held.value == null) { held.value = (value: bool) => { latest.value(value); }; }
            return held.value;
        }

        /**
         * A handler (Events.IntHandler) an effect calls that always sees this render's values, without being one of its dependencies.
         *
         * @param body The handler.
         * @returns The same handler every render, calling the newest body.
         */
        public static function useEffectEvent(body: Events.IntHandler): Events.IntHandler
        {
            const latest = Hooks.keep<Events.IntHandler>(body);
            latest.value = body;
            const held = Hooks.keep<Events.IntHandler>(null);
            if (held.value == null) { held.value = (index: int) => { latest.value(index); }; }
            return held.value;
        }

        /**
         * A handler (Events.NumberHandler) an effect calls that always sees this render's values, without being one of its dependencies.
         *
         * @param body The handler.
         * @returns The same handler every render, calling the newest body.
         */
        public static function useEffectEvent(body: Events.NumberHandler): Events.NumberHandler
        {
            const latest = Hooks.keep<Events.NumberHandler>(body);
            latest.value = body;
            const held = Hooks.keep<Events.NumberHandler>(null);
            if (held.value == null) { held.value = (value: double) => { latest.value(value); }; }
            return held.value;
        }

        /**
         * A context: a value given to everything under a provider, read with useContext or use.
         *
         * @param defaultValue What is read where no provider gives one.
         * @returns The context.
         * @example
         * const Theme = createContext<string>("light");
         */
        public static function createContext<T>(defaultValue: T): Context<T> { return new Context<T>(defaultValue); }

        /**
         * Marks work as a transition (it runs now here: nothing runs at the same time; useTransition is the one that waits a frame).
         *
         * @param action The work.
         */
        public static function startTransition(action: Effect) { action(); }

        /**
         * A promise's value in a render. Until it settles the component suspends, and the nearest <Suspense> shows its fallback.
         *
         * @param promise The promise.
         * @returns Its value (its error thrown if it was rejected).
         */
        public static function use<T>(promise: Promise<T>): T
        {
            if (!Hooks.rendering()) { throw new HookOutsideRenderException("use(promise) was called outside a component's render"); }
            if (promise.settled())
            {
                const value: T = promise.outcome();
                return value;
            }
            throw new SuspendException(promise);
        }

        /**
         * Reads a context, as useContext does, and may be called in a condition or a loop too.
         *
         * @param context The context.
         * @returns The nearest provider's value, or its default.
         */
        public static function use<T>(context: Context<T>): T { return Hooks.inherit<T>(context); }

        /**
         * State behind a reducer: `dispatch(action)` and the reducer works out the next state.
         *
         * @param reduce The next state from the state and an action.
         * @param initial The first state.
         * @returns `{ value, dispatch }`.
         */
        public static function useReducer<TState, TAction>(reduce: Reducer<TState, TAction>, initial: TState): Reduced<TState, TAction>
        {
            return Hooks.reduce<TState, TAction>(reduce, initial);
        }

        /**
         * The nearest provider's value of a context, or its default.
         *
         * @param context The context.
         * @returns The value.
         */
        public static function useContext<T>(context: Context<T>): T { return Hooks.inherit<T>(context); }

        /**
         * The part of a store a selector picks; the component renders again only when that part changes (numbers and text by value, objects by being the same object).
         *
         * @param store The store (the game's state, outside the tree).
         * @param pick Picks the part.
         * @returns The part.
         * @example
         * const coins = useStore(Game.money, m => m.coins);
         */
        public static function useStore<T, R>(store: Store<T>, pick: Store<T>.Pick<R>): R
        {
            Hooks.watch<T>(store, (state: T) => pick(state));
            return pick(store.get());
        }

        /**
         * A store's whole value; renders whenever it is set to something else.
         *
         * @param store The store.
         * @returns Its value.
         */
        public static function useStore<T>(store: Store<T>): T { return Hooks.watch<T>(store, (state: T) => state); }

        private static function held<T>(callback: T, deps: any[]): T
        {
            const owner = Hooks.owner();
            const at = Hooks.take();
            const found = owner.slotAt(at);
            let cell: Memo<T> = null;
            if (found == null) { cell = new Memo<T>(); owner.putSlot(at, cell); }
            else { cell = (Memo<T>)found; }
            if (!cell.primed || !Hooks.same(cell.deps, deps))
            {
                cell.primed = true;
                cell.deps = deps;
                cell.value = callback;
            }
            return cell.value;
        }

        /**
         * A pointer or drag handler kept the same while its dependencies hold.
         *
         * @param callback The handler.
         * @param deps What it depends on.
         * @returns The handler kept.
         */
        public static function stable(callback: Events.HandlerOf, deps: any[]): Events.HandlerOf { return Hooks.held<Events.HandlerOf>(callback, deps); }
        /**
         * A handler kept the same while its dependencies hold.
         *
         * @param callback The handler.
         * @param deps What it depends on.
         * @returns The handler kept.
         */
        public static function stable(callback: Events.Handler, deps: any[]): Events.Handler { return Hooks.held<Events.Handler>(callback, deps); }

        /**
         * State behind a reducer (what useReducer is): the call site says what happened and one function decides what that means. The reducer is this render's, as it may close over this render's props.
         *
         * @param reduce The reducer.
         * @param initial The first state.
         * @returns The state.
         */
        public static function reduce<TState, TAction>(
            reduce: Reducer<TState, TAction>, initial: TState): Reduced<TState, TAction>
        {
            const owner = Hooks.owner();
            const at = Hooks.take();
            const found = owner.slotAt(at);
            if (found == null)
            {
                const made = new Reduced<TState, TAction>(owner, initial, reduce);
                owner.putSlot(at, made);
                return made;
            }
            const cell: Reduced<TState, TAction> = (Reduced<TState, TAction>)found;
            cell.retarget(reduce);
            return cell;
        }

        /**
         * The value the nearest provider above gives a context, or its default (what useContext is).
         *
         * @param context The context.
         * @returns The value.
         */
        public static function inherit<T>(context: Context<T>): T
        {
            const owner = Hooks.owner();
            let at = owner;
            let value = context.fallback;
            while (at != null)
            {
                const found = at.provided(context.id);
                if (found != null) { value = ((Ref<T>)found).value; break; }
                at = at.parent;
            }
            owner.readContext(context.id, value, context.fallback);
            return value;
        }

        /**
         * The value the nearest provider at or above a fiber gives a context now. Not for apps.
         *
         * @param from The fiber.
         * @param contextId The context's id.
         * @param fallback What is read when none gives one.
         * @returns The value.
         */
        public static function nearest(from: Fiber, contextId: int, fallback: any): any
        {
            let at = from;
            while (at != null)
            {
                const found = at.provided(contextId);
                if (found != null) { const ref: any = found; return ref.value; }
                at = at.parent;
            }
            return fallback;
        }

        /**
         * A store's part, subscribed to while the component is in the tree (what useStore is). The component wakes when what the selector returns changes, not on every write.
         *
         * @param store The store.
         * @param selector Picks the part.
         * @returns The part.
         */
        public static function watch<T>(store: Store<T>, selector: Selector<T>): T
        {
            const owner = Hooks.owner();
            const at = Hooks.take();
            const found = owner.slotAt(at);
            if (found == null) { owner.putSlot(at, new Subscription<T>(store, owner, at)); }
            store.watch(owner, at, selector, selector(store.get()));
            return store.get();
        }

        /**
         * Gives a context's value to everything under this component (its children, not itself). Called from a render.
         *
         * @param context The context.
         * @param value The value.
         * @example
         * Hooks.provide(Theme, "dark");
         */
        public static function provide<T>(context: Context<T>, value: T)
        {
            const owner = Hooks.owner();
            owner.provide(context.id, new Ref<T>(value));
        }
    }

    /** What `use(promise)` throws while the promise is pending: caught where the component renders, and told to the nearest <Suspense>. */
    public class SuspendException extends Exception
    {
        /** The promise waited for. */
        public promise: any;
        /** @param promise The promise waited for. */
        public SuspendException(promise: any) { super("a component suspended while rendering, waiting for a promise"); self.promise = promise; }
    }

    /** A named value down the tree: given by a provider (Hooks.provide), read with useContext or use. Made with createContext. */
    public class Context<T>
    {
        /** Its identity (two contexts of one type do not collide). */
        public id: int;
        /** What is read where no provider gives one. */
        public fallback: T;
        /** @param fallback What is read where no provider gives one. */
        public Context(fallback: T) { self.id = ContextIds.take(); self.fallback = fallback; }
    }

    /** One count for every context of every type. Not for apps. */
    public static class ContextIds
    {
        private static next: int = 1;

        /** @returns The next context's id. */
        public static function take(): int
        {
            const id = ContextIds.next;
            ContextIds.next = ContextIds.next + 1;
            return id;
        }
    }
}
