namespace ASL.Tests.Library;

public class ReactInputTests
{
    [Fact]
    public void EveryKeyDispatchesAndReleasesByItsOwnIndex()
    {
        const string Body = """
            import { Key, KeyCode, Keys, isKeyHeld } from React.Input;
            import { Events, Ref } from React;

            let last = 0;
            const ids = new int[KeyCode.count()];
            for (let i = 1; i < ids.length; i++)
            {
                const code = i;
                ids[i] = Keys.add((Key)i, new Ref<Events.Handler>(() => { last = code; }));
            }
            for (let i = 1; i < ids.length; i++)
            {
                if (!Keys.dispatch(i, 0, true, false, true) || last != i || !isKeyHeld((Key)i)) { return false; }
                if (Keys.dispatch(i, 0, false, false, true) || isKeyHeld((Key)i)) { return false; }
                Keys.remove(ids[i]);
                if (Keys.fire((Key)i)) { return false; }
            }
            return !Keys.dispatch(-1, 0, true, false, true) && !Keys.dispatch(ids.length, 1, true, false, true)
                && !isKeyHeld(Key.None) && !isKeyHeld(Key.W, 1) && !isKeyHeld(Key.GamepadA, -1);
            """;
        using var script = ASLScript.Forge(Body);
        Assert.Equal(true, script.Run());
    }

    [Fact]
    public void PlayersShareHoldsAcrossRepeatsConsumedPressesAndDisconnects()
    {
        const string Body = """
            import { Key, Keys, isKeyHeld } from React.Input;
            import { Events, Ref } from React;

            let shared = 0;
            let local = 0;
            const a = (int)Key.GamepadA;
            Keys.add(Key.GamepadA, new Ref<Events.Handler>(() => { shared++; }));
            Keys.add(Key.GamepadA, new Ref<Events.Handler>(() => { local++; }), 2);
            if (!Keys.dispatch(a, 1, true, false, true) || !Keys.dispatch(a, 2, true, false, true)) { return false; }
            if (Keys.dispatch(a, 3, true, false, false) || !isKeyHeld(Key.GamepadA, 3)) { return false; }
            Keys.dispatch(a, 2, true, true, true);
            Keys.dispatch(a, 2, true, false, false);
            Keys.dispatch(a, 1, false, false, true);
            Keys.dispatch(a, 1, false, false, true);
            if (shared != 1 || local != 2 || isKeyHeld(Key.GamepadA, 1) || !isKeyHeld(Key.GamepadA, 2)) { return false; }
            Keys.releasePlayer(2);
            Keys.releasePlayer(2);
            if (!isKeyHeld(Key.GamepadA) || isKeyHeld(Key.GamepadA, 2)) { return false; }
            Keys.dispatch(a, 3, false, false, true);
            if (isKeyHeld(Key.GamepadA)) { return false; }
            return Keys.dispatch(a, 2, true, false, true) && local == 3 && shared == 1;
            """;
        using var script = ASLScript.Forge(Body);
        Assert.Equal(true, script.Run());
    }

    [Fact]
    public void HandlersCanBeRemovedInAnyOrderAndDuringDispatch()
    {
        const string Body = """
            import { Key, Keys } from React.Input;
            import { Events, Ref } from React;

            let hits = 0;
            const first = Keys.add(Key.Mouse4, new Ref<Events.Handler>(() => { hits++; }));
            const middle = Keys.add(Key.Mouse4, new Ref<Events.Handler>(() => { hits = -100; }));
            let last = 0;
            last = Keys.add(Key.Mouse4, new Ref<Events.Handler>(() => { hits = hits + 10; Keys.remove(last); }));
            const disabled = Keys.add(Key.Mouse4, new Ref<Events.Handler>(null));
            Keys.remove(middle);
            Keys.remove(middle);
            if (!Keys.fire(Key.Mouse4) || hits != 10 || !Keys.fire(Key.Mouse4) || hits != 11) { return false; }
            Keys.remove(first);
            Keys.remove(disabled);
            return !Keys.fire(Key.Mouse4);
            """;
        using var script = ASLScript.Forge(Body);
        Assert.Equal(true, script.Run());
    }

    [Fact]
    public void HookFollowsPlayerAndLatestRenderAndUnmounts()
    {
        const string Body = """
            module Example
            {
                import { Key, Keys, useKey } from React.Input;
                import { ScreenStack, Tag } from React;
                import { div } from React.Html;

                public class App
                {
                    public static score = 0;
                    public static function run(): bool
                    {
                        const screens = new ScreenStack();
                        const y = (int)Key.GamepadY;
                        screens.push("panel", <Panel player={1} points={1} />);
                        screens.update();
                        Keys.dispatch(y, 1, true, false, true);
                        screens.set("panel", <Panel player={1} points={2} />);
                        screens.update();
                        Keys.dispatch(y, 1, true, false, true);
                        screens.set("panel", <Panel player={2} points={4} />);
                        screens.update();
                        if (Keys.dispatch(y, 1, true, false, true)) { return false; }
                        Keys.dispatch(y, 2, true, false, true);
                        if (!Keys.fire(Key.W) || App.score != 17) { return false; }
                        screens.pop();
                        screens.update();
                        return !Keys.dispatch(y, 2, true, false, true) && !Keys.fire(Key.W);
                    }
                }

                public function Panel(player: int, points: int): Tag
                {
                    useKey(Key.GamepadY, () => { App.score = App.score + points; }, player);
                    useKey(Key.W, () => { App.score = App.score + 10; });
                    return <div />;
                }
            }
            """;
        using var script = ASLScript.Forge(Body);
        Assert.Equal(true, script.Run());
    }

    [Fact]
    public void StringShortcutsAreRejectedAtCompileTime()
    {
        const string Body = """
            import { useKey, isKeyHeld } from React.Input;
            useKey("P2:GamepadA", () => {});
            return isKeyHeld("MouseLeft");
            """;
        var error = Assert.Throws<ASLCompileException>(() => ASLScript.Forge(Body));
        Assert.Contains("useKey", error.Message);
        Assert.Contains("isKeyHeld", error.Message);
    }
}
