module Example
{
    import { Tag, State, Events, Store, Stylesheet, ScreenStack, Dock, Fiber } from React;
    import { useState, useStore, useCallback, useMemo } from React.Hooks;
    // The tags, imported as names, so they are written the way markup is written: `<div>`, not
    // `<div>`. An import from a TYPE takes its public statics - see docs/ASL.md.
    import { div, row, text, button, ul, li, h2 } from React.Html;
    import { List } from System.Collections;

    // A user interface that re-renders itself.
    //
    // `elements.asl` shows what a `<tag>` is: a method call that returns a Tag. This shows what happens
    // when something keeps the result and compares it with the next one - which is the whole of what a
    // UI framework is, and the reason the tags were worth having.
    //
    // The problem it solves is the one every editor has. A hierarchy panel and an inspector are looking
    // at the same fact: which object is selected. If either of them owns it, the other has to be told,
    // and then there are two copies and they disagree. Here neither owns it - a store does - and both
    // read it through a selector, so a click in one is a re-render of the other and there is nothing to
    // keep in step.

    // ---- the state everything shares -----------------------------------------------------------

    public class Selection
    {
        public name: string = "";
        public health: int;
        public Selection(name: string, health: int) { self.name = name; self.health = health; }
    }

    public class Editor
    {
        // One value, outside the tree. Not a singleton for its own sake: it is outside because the
        // panels that read it come and go and the selection does not.
        public static selected: Store<Selection> = new Store<Selection>(new Selection("", 0));

        // A stylesheet is an object, and ASL writes objects literally - so it is written, not quoted.
        public static skin: Stylesheet = Stylesheet.create({
            panel:          { padding: 8 },
            row:            { height: 20 },
            "row:selected": { background: "#2d5c88" },
            title:          { size: 14, weight: "bold" }
        });
    }

    // ---- the panels ----------------------------------------------------------------------------

    public class Panels
    {
        // A component: `<Panels.Hierarchy names={...} />` names it and hands over its props. It does not
        // render there - the reconciler decides whether this one needs to, which is what lets an
        // untouched panel cost nothing at all.
        public static function Hierarchy(names: List<string>): Tag
        {
            // Subscribed to a SLICE. This panel wakes when the selected name changes and sleeps
            // through every other write to the store.
            const chosen = useStore(Editor.selected, s => s.name);

            // Made again only when the names or the choice change. Each row's
            // handler closes over its own name.
            const rows = useMemo(() => names.select(name =>
                <li key={name} cls="row" selected={name == chosen}
                    onClick={(e: any) => { Editor.selected.set(new Selection(name, 100)); }}>
                    {name}
                </li>), [names, chosen]);

            return <div cls="panel">
                <h2 cls="title">Hierarchy</h2>
                <ul>{rows}</ul>
            </div>;
        }

        public static function Inspector(): Tag
        {
            const chosen = useStore(Editor.selected);

            // Local state: whether the section is folded. Nothing outside this panel has any business
            // knowing it, so it lives in the panel and goes away with it.
            const open = useState(true);
            const fold = useCallback((e: any) => open.set(o => !o), []);

            if (chosen.name.length == 0)
            {
                return <div cls="panel"><text value="Nothing selected" /></div>;
            }

            return <div cls="panel">
                <h2 cls="title">Inspector</h2>
                <button label={open.value ? "fold" : "unfold"} onClick={fold} />
                {open.value
                    ? <div>
                          <text value={"name: " + chosen.name} />
                          <text value={"health: " + chosen.health} />
                      </div>
                    : <text value="" />}
            </div>;
        }
    }

    public class Program
    {
        private static names: List<string> = new List<string> { "Camera", "Player", "Light" };

        public static function run(): string
        {
            let log = "";

            const dock = new Dock();
            dock.add("hierarchy", "left", <Panels.Hierarchy names={Program.names} />);
            dock.add("inspector", "right", <Panels.Inspector />);

            dock.update();
            log = log + "start:     " + dock.describe() + "\n";

            // A click in the hierarchy: the host says which element heard it, the handler there runs.
            // Nothing tells the inspector anything.
            dock.fire(dock.nth("li", 1), "click");
            log = log + "clicked:   dirty=" + dock.needsRender() + "\n";
            dock.update();
            log = log + "selected:  " + dock.describe() + "\n";

            // Local state in one panel does not disturb the other.
            dock.fire(dock.find("button"), "click");
            dock.update();
            log = log + "folded:    " + dock.describe() + "\n";

            // Idle costs one bool.
            log = log + "idle:      did=" + dock.update() + " renders=" + dock.renderCount() + "\n";

            // A style, resolved the way a host resolves one: the class, then the state variant.
            log = log + "row:       " + Editor.skin.resolve("row") + "\n";
            log = log + "row:hover: " + Editor.skin.resolve("row", "selected", null) + "\n";

            // The same components, driven as a game's screen stack instead of an editor's dock.
            const screen = new ScreenStack();
            screen.push("hud", <text value="hud" />);
            screen.push("pause", <Panels.Inspector />);
            screen.update();
            log = log + "screens:   " + screen.describe() + " depth=" + screen.depth() + "\n";
            screen.pop();
            screen.update();
            log = log + "closed:    " + screen.describe() + "\n";

            return log;
        }
    }
}
