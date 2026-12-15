namespace ASL.Tests.Library;

/// <summary>React's hooks as React runs them: the three effect phases and their order (children before parents
/// when mounting and updating, parents before children when unmounting, every cleanup of a phase before its
/// bodies), and useId, useSyncExternalStore, useTransition, useDeferredValue, useOptimistic, useActionState,
/// useEffectEvent, useImperativeHandle, use and createContext.</summary>
public class ReactHookTests
{
    private const string Source = """
module Example
{
    import { Tag, ScreenStack, State, Ref, Hooks, Transition, Optimistic, ActionState, Effect, Cleanup, Subscribe, AsyncReducer, Reducer, Compute } from React;
    import { useState, useEffect, useLayoutEffect, useInsertionEffect, useImperativeHandle, useId, useSyncExternalStore,
        useTransition, useDeferredValue, useOptimistic, useActionState, useEffectEvent, use, createContext } from React.Hooks;
    import { div, text } from React.Html;
    import { List } from System.Collections;
    import { EventLoop, Promise } from System;

    public class Log { public static text: string = ""; public static function add(s: string) { Log.text = Log.text + s + "\n"; } }

    // A store outside React, as a game system would be
    public class Counter
    {
        public static value = 0;
        public static listeners = new List<Effect>();
        public static subscribe: Subscribe = (onChange: Effect) => {
            Counter.listeners.add(onChange);
            return () => { Counter.listeners.remove(onChange); };
        };
        public static snapshot: Compute<int> = () => Counter.value;
        public static function bump() { Counter.value++; foreach (const listener in Counter.listeners.toList()) { listener(); } }
    }

    public class Probe
    {
        public static transition: Transition;
        public static count: State<int>;
        public static latestCount: State<int>;
        public static optimistic: Optimistic<int, int>;
        public static action: ActionState<int, int>;
        public static later: ActionState<int, int>;
        public static logLatest: Effect;
    }

    public class Theme { public static size = createContext<int>(12); }

    public function Child(n: int): Tag
    {
        useInsertionEffect(() => { Log.add("child insert " + n); return () => { Log.add("child insert cleanup " + n); }; }, [n]);
        useLayoutEffect(() => { Log.add("child layout " + n); return () => { Log.add("child layout cleanup " + n); }; }, [n]);
        useEffect(() => { Log.add("child effect " + n); return () => { Log.add("child effect cleanup " + n); }; }, [n]);
        return <text value={"c" + n} />;
    }

    public function Parent(n: int): Tag
    {
        useLayoutEffect(() => { Log.add("parent layout " + n); return () => { Log.add("parent layout cleanup " + n); }; }, [n]);
        useEffect(() => { Log.add("parent effect " + n); return () => { Log.add("parent effect cleanup " + n); }; }, [n]);
        return <div><Child n={n} /></div>;
    }

    public function Ids(): Tag
    {
        const a = useId();
        const b = useId();
        Log.add("ids " + a + " " + b);
        return <text value={a} />;
    }

    public function External(): Tag
    {
        const value = useSyncExternalStore<int>(Counter.subscribe, Counter.snapshot);
        return <text value={"external " + value} />;
    }

    public function Pending(): Tag
    {
        const transition = useTransition();
        const count = useState(0);
        Probe.transition = transition;
        Probe.count = count;
        return <text value={"pending=" + transition.isPending + " count=" + count.value} />;
    }

    public function Lagging(value: string): Tag
    {
        const shown = useDeferredValue(value);
        const first = useDeferredValue(value, "initial");
        return <text value={shown + "/" + first} />;
    }

    public function Likes(likes: int): Tag
    {
        const optimistic = useOptimistic<int, int>(likes, (current: int, added: int) => current + added);
        Probe.optimistic = optimistic;
        return <text value={"likes " + optimistic.value} />;
    }

    public function Actions(): Tag
    {
        const step: AsyncReducer<int, int> = (total: int, added: int) => Promise.resolve(total + added);
        const add: Reducer<int, int> = (total: int, added: int) => total + added;
        const now = useActionState<int, int>(add, 0);
        const later = useActionState<int, int>(step, 100);
        Probe.action = now;
        Probe.later = later;
        return <text value={"sync " + now.value + " async " + later.value + " pending " + later.isPending} />;
    }

    public function Latest(): Tag
    {
        const count = useState(1);
        Probe.latestCount = count;
        const report = useEffectEvent(() => { Log.add("latest count " + count.value); });
        useEffect(() => { Probe.logLatest = report; }, []);
        return <text value={"count " + count.value} />;
    }

    public function Handle(n: int, handle: Ref<string>): Tag
    {
        useImperativeHandle<string>(handle, () => "handle " + n, [n]);
        return <text value="h" />;
    }

    public function Themed(big: bool): Tag
    {
        let size = 0;
        if (big) { size = use(Theme.size); }
        return <text value={"size " + size} />;
    }

    public function Provided(): Tag
    {
        Hooks.provide<int>(Theme.size, 20);
        return <div><Themed big={true} /><Themed big={false} /></div>;
    }

    public class Program
    {
        public static function run(): string
        {
            const phases = new ScreenStack();
            phases.push("p", <Parent n={1} />);
            phases.update();
            Log.add("-- update");
            phases.set("p", <Parent n={2} />);
            phases.update();
            Log.add("-- unmount");
            phases.pop();
            phases.update();

            const ids = new ScreenStack();
            ids.push("i", <Ids />);
            ids.update();
            ids.set("i", <Ids />);
            ids.update();

            const external = new ScreenStack();
            external.push("e", <External />);
            external.update();
            Log.add("external " + external.describe() + " listeners=" + Counter.listeners.count());
            Counter.bump();
            external.update();
            Log.add("external " + external.describe());
            external.pop();
            external.update();
            Log.add("external listeners after unmount=" + Counter.listeners.count());

            const pending = new ScreenStack();
            pending.push("t", <Pending />);
            pending.update();
            Log.add("transition " + pending.describe());
            Probe.transition.start(() => { Probe.count.set(5); });
            pending.update();
            Log.add("transition " + pending.describe());
            EventLoop.tick();
            pending.update();
            Log.add("transition " + pending.describe());

            const lagging = new ScreenStack();
            lagging.push("d", <Lagging value="a" />);
            lagging.update();
            Log.add("deferred " + lagging.describe());
            EventLoop.tick();
            lagging.update();
            Log.add("deferred " + lagging.describe());
            lagging.set("d", <Lagging value="b" />);
            lagging.update();
            Log.add("deferred " + lagging.describe());
            EventLoop.tick();
            lagging.update();
            Log.add("deferred " + lagging.describe());

            const likes = new ScreenStack();
            likes.push("o", <Likes likes={10} />);
            likes.update();
            Log.add("optimistic " + likes.describe());
            Probe.optimistic.add(1);
            likes.update();
            Log.add("optimistic " + likes.describe());
            Probe.optimistic.add(2);
            likes.update();
            Log.add("optimistic " + likes.describe());
            likes.set("o", <Likes likes={11} />);
            likes.update();
            Log.add("optimistic " + likes.describe());

            const actions = new ScreenStack();
            actions.push("a", <Actions />);
            actions.update();
            Log.add("action " + actions.describe());
            Probe.action.dispatch(5);
            actions.update();
            Log.add("action " + actions.describe());
            Probe.later.dispatch(1);
            Probe.later.dispatch(2);
            actions.update();
            Log.add("action " + actions.describe());
            EventLoop.tick();
            actions.update();
            Log.add("action " + actions.describe());

            const latest = new ScreenStack();
            latest.push("l", <Latest />);
            latest.update();
            Probe.latestCount.set(7);
            latest.update();
            Log.add("effect event " + latest.describe());
            Probe.logLatest();

            const handle = new Ref<string>("none");
            const handles = new ScreenStack();
            handles.push("h", <Handle n={1} handle={handle} />);
            handles.update();
            Log.add("handle " + handle.value);
            handles.set("h", <Handle n={2} handle={handle} />);
            handles.update();
            Log.add("handle " + handle.value);
            handles.pop();
            handles.update();
            Log.add("handle cleared " + (handle.value == null));

            const themed = new ScreenStack();
            themed.push("c", <Provided />);
            themed.update();
            Log.add("context " + themed.describe());
            themed.set("c", <Themed big={true} />);
            themed.update();
            Log.add("context " + themed.describe());
            return Log.text;
        }
    }
}
""";

    private const string Expected = """
child insert 1
child layout 1
parent layout 1
child effect 1
parent effect 1
-- update
child insert cleanup 1
child insert 2
child layout cleanup 1
parent layout cleanup 1
child layout 2
parent layout 2
child effect cleanup 1
parent effect cleanup 1
child effect 2
parent effect 2
-- unmount
parent layout cleanup 2
child insert cleanup 2
child layout cleanup 2
parent effect cleanup 2
child effect cleanup 2
ids «r0» «r1»
ids «r0» «r1»
external 'external 0' listeners=1
external 'external 1'
external listeners after unmount=0
transition 'pending=false count=0'
transition 'pending=true count=0'
transition 'pending=false count=5'
deferred 'a/initial'
deferred 'a/a'
deferred 'a/a'
deferred 'b/b'
optimistic 'likes 10'
optimistic 'likes 11'
optimistic 'likes 13'
optimistic 'likes 11'
action 'sync 0 async 100 pending false'
action 'sync 5 async 100 pending false'
action 'sync 5 async 100 pending true'
action 'sync 5 async 103 pending false'
effect event 'count 7'
latest count 7
handle handle 1
handle handle 2
handle cleared true
context div('size 20' 'size 0')
context 'size 12'
""";

    // Suspense with use(promise): the fallback while it is pending (nothing below committed, no effects), the content
    // once it settles, and a suspend with no boundary an error with React's message
    private const string SuspenseSource = """
module Example
{
    import { Tag, ScreenStack, Suspense } from React;
    import { use, useEffect } from React.Hooks;
    import { text, div } from React.Html;
    import { Promise, EventLoop } from System;

    public class Log { public static text: string = ""; public static function add(s: string) { Log.text = Log.text + s + "\n"; } }

    public class Data
    {
        public static finish: (value: string) => void = null;
        public static profile: Promise<string> = new Promise<string>((resolve, reject) => { Data.finish = resolve; });
    }

    public function Profile(): Tag
    {
        const name = use(Data.profile);
        useEffect(() => { Log.add("profile effect " + name); }, []);
        return <text value={"name " + name} />;
    }

    public function Sibling(): Tag
    {
        useEffect(() => { Log.add("sibling effect"); }, []);
        return <text value="sibling" />;
    }

    public class Program
    {
        public static function run(): string
        {
            const screen = new ScreenStack();
            screen.push("s", <div><Suspense fallback={<text value="loading" />}><Sibling /><Profile /></Suspense></div>);
            screen.update();
            Log.add("pending " + screen.describe());
            Data.finish("Ada");
            EventLoop.drain();
            screen.update();
            Log.add("settled " + screen.describe());

            const bare = new ScreenStack();
            bare.push("b", <Profile />);
            let failed = "";
            Data.profile = new Promise<string>((resolve, reject) => { });
            try { bare.update(); } catch (InvalidOperationException e) { failed = e.message(); }
            Log.add("no boundary: " + failed);
            return Log.text;
        }
    }
}
""";

    private const string SuspenseExpected = """
pending div('loading')
sibling effect
profile effect Ada
settled div('sibling' 'name Ada')
no boundary: A component suspended while rendering, but no <Suspense> boundary was found to show a fallback
""";

    [Fact]
    public void SuspenseShowsItsFallbackUntilThePromiseSettles()
    {
        using ASLScript script = ASLScript.Forge(SuspenseSource, new ASLOptions { FileName = "suspense.asl" });
        Assert.Equal(SuspenseExpected.ReplaceLineEndings("\n").TrimEnd(), (script.Run() as string)?.ReplaceLineEndings("\n").TrimEnd());
    }

    [Fact]
    public void ReactsHooksRunAsReactRunsThem()
    {
        using ASLScript script = ASLScript.Forge(Source, new ASLOptions { FileName = "react.asl" });
        Assert.Equal(Expected.ReplaceLineEndings("\n").TrimEnd(), (script.Run() as string)?.ReplaceLineEndings("\n").TrimEnd());
    }
}
