module React.Html
{
    import { Tag, Element, Events, Screens } from React;
    import { List } from System.Collections;

    // The intrinsics: the tags a host draws. Each makes a Tag with the props it was given (the values
    // themselves; handlers are functions in props) and its children. Imported by name:
    // `import { div, text, button } from React.Html;`
    //
    // `enter`/`exit` say how an element comes in and goes out ({ fade: true, x, y, scale, duration,
    // delay, spring }); `animate` is where it rests ({ x, y, scale, rotate, opacity, duration, spring }),
    // moved to whenever it changes. Pointer and drag handlers hear { x, y, localX, localY, dx, dy,
    // wheel, button }.

    // A tag with what every box takes
    private function Box(type: string, key: string, cls: string, style, children: any[]): Tag
    {
        const made = new Tag(type, key);
        if (cls.length > 0) { made.prop("cls", cls); }
        if (style != null) { made.prop("style", style); }
        made.children = Element.kids(children);
        return made;
    }

    private function Motion(made: Tag, enter, exit, animate): Tag
    {
        if (enter != null) { made.prop("enter", enter); }
        if (exit != null) { made.prop("exit", exit); }
        if (animate != null) { made.prop("animate", animate); }
        return made;
    }

    /** What `div` takes. */
    public type DivProps = {
        /** Tells it apart from its siblings in a list, so it keeps its state when they move. */
        key?: string,
        /** Its id. */
        id?: string,
        /** Classes of the UI's stylesheet (styles.json), space separated, with their `:hover` and `:pressed` looks. */
        cls?: string,
        /**
         * Its style: `{ padding: 8, backgroundColor: "#223" }`, or a list of them, later ones winning (`[styles.card,
         * chosen ? styles.chosen : null]`).
         */
        style?,
        /** How it comes in: `{ fade: true, x, y, scale, duration, delay, spring }`. */
        enter?,
        /** How it goes out: `{ fade: true, x, y, scale, duration, delay, spring }`. */
        exit?,
        /** Where it rests, moved to whenever it changes: `{ x, y, scale, rotate, opacity, duration, spring }`. */
        animate?,
        /** Clicked or tapped: `{ x, y, localX, localY, button }`. */
        onClick?: Events.HandlerOf,
        /** The pointer comes over it. */
        onEnter?: Events.Handler,
        /** The pointer leaves it. */
        onLeave?: Events.Handler,
        /** A button goes down on it: `{ x, y, localX, localY, button }`. */
        onDown?: Events.HandlerOf,
        /** A button comes up on it. */
        onUp?: Events.HandlerOf,
        /** The pointer moves over it: `{ x, y, localX, localY }`. */
        onMove?: Events.HandlerOf,
        /** The wheel turns over it: `{ wheel, x, y }`. */
        onWheel?: Events.HandlerOf,
        /** A drag starts on it: `{ x, y, localX, localY, dx, dy, button }`. */
        onDragStart?: Events.HandlerOf,
        /** It is dragged: `{ x, y, dx, dy }`. */
        onDrag?: Events.HandlerOf,
        /** The drag ends. */
        onDragEnd?: Events.HandlerOf,
        /** What is inside it. */
        children?: any[],
    };

    /**
     * A box: the building block, laid out with flexbox.
     *
     * @example
     * <div cls="card" onClick={pick}>{title}</div>
     */
    public function div({
        key = "", id = "", cls = "", style = null, enter = null, exit = null, animate = null, onClick = null,
        onEnter = null, onLeave = null, onDown = null, onUp = null, onMove = null, onWheel = null, onDragStart = null,
        onDrag = null, onDragEnd = null, children = null,
    }: DivProps): Tag
    {
        const made = Motion(Box("div", key, cls, style, children), enter, exit, animate);
        if (id.length > 0) { made.prop("id", id); }
        if (onClick != null) { made.prop("onClick", onClick); }
        if (onEnter != null) { made.prop("onEnter", onEnter); }
        if (onLeave != null) { made.prop("onLeave", onLeave); }
        if (onDown != null) { made.prop("onDown", onDown); }
        if (onUp != null) { made.prop("onUp", onUp); }
        if (onMove != null) { made.prop("onMove", onMove); }
        if (onWheel != null) { made.prop("onWheel", onWheel); }
        if (onDragStart != null) { made.prop("onDragStart", onDragStart); }
        if (onDrag != null) { made.prop("onDrag", onDrag); }
        if (onDragEnd != null) { made.prop("onDragEnd", onDragEnd); }
        return made;
    }

    /** What `span` takes. */
    public type SpanProps = {
        /** Tells it apart from its siblings in a list, so it keeps its state when they move. */
        key?: string,
        /** Classes of the UI's stylesheet (styles.json), space separated, with their `:hover` and `:pressed` looks. */
        cls?: string,
        /**
         * Its style: `{ padding: 8, backgroundColor: "#223" }`, or a list of them, later ones winning (`[styles.card,
         * chosen ? styles.chosen : null]`).
         */
        style?,
        /** What is inside it. */
        children?: any[],
    };

    /** Inline content. */
    public function span({ key = "", cls = "", style = null, children = null }: SpanProps): Tag
    {
        return Box("span", key, cls, style, children);
    }

    /** What `text` takes. */
    public type TextProps = {
        /** Tells it apart from its siblings in a list, so it keeps its state when they move. */
        key?: string,
        /** Classes of the UI's stylesheet (styles.json), space separated, with their `:hover` and `:pressed` looks. */
        cls?: string,
        /**
         * Its style: `{ padding: 8, backgroundColor: "#223" }`, or a list of them, later ones winning (`[styles.card,
         * chosen ? styles.chosen : null]`).
         */
        style?,
        /** Where it rests, moved to whenever it changes: `{ x, y, scale, rotate, opacity, duration, spring }`. */
        animate?,
    };

    /**
     * A run of text: `value`
     *
     * @param value The text.
     */
    public function text(value: string, { key = "", cls = "", style = null, animate = null }: TextProps): Tag
    {
        const made = Box(Element.text, key, cls, style, null);
        made.prop("value", value);
        if (animate != null) { made.prop("animate", animate); }
        return made;
    }

    /** What `p` takes. */
    public type PProps = {
        /** Tells it apart from its siblings in a list, so it keeps its state when they move. */
        key?: string,
        /** Classes of the UI's stylesheet (styles.json), space separated, with their `:hover` and `:pressed` looks. */
        cls?: string,
        /**
         * Its style: `{ padding: 8, backgroundColor: "#223" }`, or a list of them, later ones winning (`[styles.card,
         * chosen ? styles.chosen : null]`).
         */
        style?,
        /** What is inside it. */
        children?: any[],
    };

    /** A paragraph. */
    public function p({ key = "", cls = "", style = null, children = null }: PProps): Tag
    {
        return Box("p", key, cls, style, children);
    }

    /** What `label` takes. */
    public type LabelProps = {
        /** Tells it apart from its siblings in a list, so it keeps its state when they move. */
        key?: string,
        /** Classes of the UI's stylesheet (styles.json), space separated, with their `:hover` and `:pressed` looks. */
        cls?: string,
        /**
         * Its style: `{ padding: 8, backgroundColor: "#223" }`, or a list of them, later ones winning (`[styles.card,
         * chosen ? styles.chosen : null]`).
         */
        style?,
    };

    /**
     * A label's text.
     *
     * @param value The text.
     */
    public function label(value: string, { key = "", cls = "", style = null }: LabelProps): Tag
    {
        const made = Box("label", key, cls, style, null);
        made.prop("value", value);
        return made;
    }

    /** What `row` takes. */
    public type RowProps = {
        /** Tells it apart from its siblings in a list, so it keeps its state when they move. */
        key?: string,
        /** Classes of the UI's stylesheet (styles.json), space separated, with their `:hover` and `:pressed` looks. */
        cls?: string,
        /**
         * Its style: `{ padding: 8, backgroundColor: "#223" }`, or a list of them, later ones winning (`[styles.card,
         * chosen ? styles.chosen : null]`).
         */
        style?,
        /** The object it stands for (an editor's row of an object). */
        oid?: int,
        /** How it comes in: `{ fade: true, x, y, scale, duration, delay, spring }`. */
        enter?,
        /** How it goes out: `{ fade: true, x, y, scale, duration, delay, spring }`. */
        exit?,
        /** Where it rests, moved to whenever it changes: `{ x, y, scale, rotate, opacity, duration, spring }`. */
        animate?,
        /** Clicked or tapped: `{ x, y, localX, localY, button }`. */
        onClick?: Events.HandlerOf,
        /** The pointer comes over it. */
        onEnter?: Events.Handler,
        /** The pointer leaves it. */
        onLeave?: Events.Handler,
        /** What is inside it. */
        children?: any[],
    };

    /** A flex row and a flex column. */
    public function row({
        key = "", cls = "", style = null, oid = 0, enter = null, exit = null, animate = null, onClick = null,
        onEnter = null, onLeave = null, children = null,
    }: RowProps): Tag
    {
        const made = Motion(Box("row", key, cls, style, children), enter, exit, animate);
        if (oid != 0) { made.prop("oid", oid); }
        if (onClick != null) { made.prop("onClick", onClick); }
        if (onEnter != null) { made.prop("onEnter", onEnter); }
        if (onLeave != null) { made.prop("onLeave", onLeave); }
        return made;
    }

    /** What `col` takes. */
    public type ColProps = {
        /** Tells it apart from its siblings in a list, so it keeps its state when they move. */
        key?: string,
        /** Classes of the UI's stylesheet (styles.json), space separated, with their `:hover` and `:pressed` looks. */
        cls?: string,
        /**
         * Its style: `{ padding: 8, backgroundColor: "#223" }`, or a list of them, later ones winning (`[styles.card,
         * chosen ? styles.chosen : null]`).
         */
        style?,
        /** How it comes in: `{ fade: true, x, y, scale, duration, delay, spring }`. */
        enter?,
        /** How it goes out: `{ fade: true, x, y, scale, duration, delay, spring }`. */
        exit?,
        /** Where it rests, moved to whenever it changes: `{ x, y, scale, rotate, opacity, duration, spring }`. */
        animate?,
        /** Clicked or tapped: `{ x, y, localX, localY, button }`. */
        onClick?: Events.HandlerOf,
        /** The pointer comes over it. */
        onEnter?: Events.Handler,
        /** The pointer leaves it. */
        onLeave?: Events.Handler,
        /** What is inside it. */
        children?: any[],
    };

    /** A flex column. */
    public function col({
        key = "", cls = "", style = null, enter = null, exit = null, animate = null, onClick = null, onEnter = null,
        onLeave = null, children = null,
    }: ColProps): Tag
    {
        const made = Motion(Box("col", key, cls, style, children), enter, exit, animate);
        if (onClick != null) { made.prop("onClick", onClick); }
        if (onEnter != null) { made.prop("onEnter", onEnter); }
        if (onLeave != null) { made.prop("onLeave", onLeave); }
        return made;
    }

    /** What `list` takes. */
    public type ListProps = {
        /** Tells it apart from its siblings in a list, so it keeps its state when they move. */
        key?: string,
        /** Classes of the UI's stylesheet (styles.json), space separated, with their `:hover` and `:pressed` looks. */
        cls?: string,
        /**
         * Its style: `{ padding: 8, backgroundColor: "#223" }`, or a list of them, later ones winning (`[styles.card,
         * chosen ? styles.chosen : null]`).
         */
        style?,
        /** Every row's height in pixels. */
        rowHeight?: float,
        /** Rows of this many items: a grid. */
        columns?: int,
        /** The space between rows, in pixels. */
        gap?: float,
        /** A row picked: `{ index }`. */
        onPick?: Events.HandlerOf,
    };

    /**
     * A long list, virtualized: only the rows on screen are made. Each row is `render(index)` (no
     * hooks inside: a row is drawn, not mounted); `onPick` hears { index }. `name` keeps the renderer.
     *
     * @param name Its name: what keeps the renderer.
     * @param count How many rows.
     * @param render Makes a row from its index.
     */
    public function list(name: string, count: int, render: Screens.RowRenderer, {
        key = "", cls = "", style = null, rowHeight = 40.0f, columns = 1, gap = 0.0f, onPick = null,
    }: ListProps): Tag
    {
        Screens.rows(name, render);
        const made = Box("list", key, cls, style, null);
        // The renderer a prop too: another function (not memoized) draws the rows on screen again
        made.prop("name", name);
        made.prop("rows", render);
        made.prop("count", count);
        made.prop("rowHeight", rowHeight);
        made.prop("columns", columns);
        made.prop("gap", gap);
        if (onPick != null) { made.prop("onPick", onPick); }
        return made;
    }

    /** What `model` takes. */
    public type ModelProps = {
        /** Tells it apart from its siblings in a list, so it keeps its state when they move. */
        key?: string,
        /** Classes of the UI's stylesheet (styles.json), space separated, with their `:hover` and `:pressed` looks. */
        cls?: string,
        /**
         * Its style: `{ padding: 8, backgroundColor: "#223" }`, or a list of them, later ones winning (`[styles.card,
         * chosen ? styles.chosen : null]`).
         */
        style?,
        /** Its colour. */
        color?: string,
        /** Turns round, degrees a second. */
        spin?: float,
        /** Tipped toward the viewer, in degrees. */
        tilt?: float,
        /** Where it rests, moved to whenever it changes: `{ x, y, scale, rotate, opacity, duration, spring }`. */
        animate?,
        /** Clicked or tapped: `{ x, y, localX, localY, button }`. */
        onClick?: Events.HandlerOf,
        /** The pointer comes over it. */
        onEnter?: Events.Handler,
        /** The pointer leaves it. */
        onLeave?: Events.Handler,
    };

    /**
     * A 3D model in the box: `mesh` a shape ("cube", "pyramid", "gem", "prism") or a model's id.
     *
     * @param mesh A shape or a model's id.
     */
    public function model(mesh: string, {
        key = "", cls = "", style = null, color = "#7aa7ff", spin = 30.0f, tilt = -20.0f, animate = null,
        onClick = null, onEnter = null, onLeave = null,
    }: ModelProps): Tag
    {
        const made = Box("model", key, cls, style, null);
        made.prop("mesh", mesh);
        made.prop("color", color);
        made.prop("spin", spin);
        made.prop("tilt", tilt);
        if (animate != null) { made.prop("animate", animate); }
        if (onClick != null) { made.prop("onClick", onClick); }
        if (onEnter != null) { made.prop("onEnter", onEnter); }
        if (onLeave != null) { made.prop("onLeave", onLeave); }
        return made;
    }

    /** What `button` takes. */
    public type ButtonProps = {
        /** Tells it apart from its siblings in a list, so it keeps its state when they move. */
        key?: string,
        /** Classes of the UI's stylesheet (styles.json), space separated, with their `:hover` and `:pressed` looks. */
        cls?: string,
        /**
         * Its style: `{ padding: 8, backgroundColor: "#223" }`, or a list of them, later ones winning (`[styles.card,
         * chosen ? styles.chosen : null]`).
         */
        style?,
        /** Pressed or typed into (true); false greys it out. */
        enabled?: bool,
        /** Clicked or tapped: `{ x, y, localX, localY, button }`. */
        onClick?: Events.HandlerOf,
        /** What is inside it. */
        children?: any[],
    };

    /**
     * A button.
     *
     * @param label What it says.
     */
    public function button(label: string, {
        key = "", cls = "", style = null, enabled = true, onClick = null, children = null,
    }: ButtonProps): Tag
    {
        const made = Box("button", key, cls, style, children);
        made.prop("label", label);
        if (!enabled) { made.prop("enabled", false); }
        if (onClick != null) { made.prop("onClick", onClick); }
        return made;
    }

    /** What `input` takes. */
    public type InputProps = {
        /** Tells it apart from its siblings in a list, so it keeps its state when they move. */
        key?: string,
        /** Classes of the UI's stylesheet (styles.json), space separated, with their `:hover` and `:pressed` looks. */
        cls?: string,
        /**
         * Its style: `{ padding: 8, backgroundColor: "#223" }`, or a list of them, later ones winning (`[styles.card,
         * chosen ? styles.chosen : null]`).
         */
        style?,
        /** Shown greyed while it is empty. */
        placeholder?: string,
        /** Pressed or typed into (true); false greys it out. */
        enabled?: bool,
        /** Every change: `{ value }`. */
        onChange?: Events.HandlerOf,
        /** Enter. */
        onSubmit?: Events.Handler,
    };

    /**
     * Typed into: `value` is what it shows (state), `onChange` hears { value }.
     *
     * @param value What it shows.
     */
    public function input(value: string, {
        key = "", cls = "", style = null, placeholder = "", enabled = true, onChange = null, onSubmit = null,
    }: InputProps): Tag
    {
        const made = Box("input", key, cls, style, null);
        made.prop("value", value);
        if (placeholder.length > 0) { made.prop("placeholder", placeholder); }
        if (!enabled) { made.prop("enabled", false); }
        if (onChange != null) { made.prop("onChange", onChange); }
        if (onSubmit != null) { made.prop("onSubmit", onSubmit); }
        return made;
    }

    /** What `check` takes. */
    public type CheckProps = {
        /** Tells it apart from its siblings in a list, so it keeps its state when they move. */
        key?: string,
        /** Classes of the UI's stylesheet (styles.json), space separated, with their `:hover` and `:pressed` looks. */
        cls?: string,
        /** The text beside it. */
        label?: string,
        /** Ticked or unticked: `{ value }`. */
        onChange?: Events.HandlerOf,
    };

    /**
     * A box ticked or not.
     *
     * @param value Ticked.
     */
    public function check(value: bool, { key = "", cls = "", label = "", onChange = null }: CheckProps): Tag
    {
        const made = Box("check", key, cls, null, null);
        made.prop("value", value);
        if (label.length > 0) { made.prop("label", label); }
        if (onChange != null) { made.prop("onChange", onChange); }
        return made;
    }

    /** What `slider` takes. */
    public type SliderProps = {
        /** Tells it apart from its siblings in a list, so it keeps its state when they move. */
        key?: string,
        /** Classes of the UI's stylesheet (styles.json), space separated, with their `:hover` and `:pressed` looks. */
        cls?: string,
        /** The value at the left end. */
        min?: float,
        /** The value at the right end. */
        max?: float,
        /** Dragged: `{ value }`. */
        onChange?: Events.HandlerOf,
        /** Let go. */
        onRelease?: Events.Handler,
    };

    /**
     * A value dragged between `min` and `max`.
     *
     * @param value Where it is.
     */
    public function slider(value: float, {
        key = "", cls = "", min = 0.0f, max = 1.0f, onChange = null, onRelease = null,
    }: SliderProps): Tag
    {
        const made = Box("slider", key, cls, null, null);
        made.prop("value", value);
        made.prop("min", min);
        made.prop("max", max);
        if (onChange != null) { made.prop("onChange", onChange); }
        if (onRelease != null) { made.prop("onRelease", onRelease); }
        return made;
    }

    /** What `gradient` takes. */
    public type GradientProps = {
        /** Tells it apart from its siblings in a list, so it keeps its state when they move. */
        key?: string,
        /** Classes of the UI's stylesheet (styles.json), space separated, with their `:hover` and `:pressed` looks. */
        cls?: string,
        /**
         * Its style: `{ padding: 8, backgroundColor: "#223" }`, or a list of them, later ones winning (`[styles.card,
         * chosen ? styles.chosen : null]`).
         */
        style?,
        /** Top to bottom (true), or left to right. */
        vertical?: bool,
    };

    /**
     * A two-colour gradient filling its box: top to bottom, or left to right when not `vertical`
     * (Frame's GradientView). Size it like any box; put it behind content with a class.
     *
     * @param from The first colour.
     * @param to The last.
     */
    public function gradient(from: string, to: string, { key = "", cls = "", style = null, vertical = true }: GradientProps): Tag
    {
        const made = Box("gradient", key, cls, style, null);
        return made.prop("from", from).prop("to", to).prop("vertical", vertical);
    }

    /** What `image` takes. */
    public type ImageProps = {
        /** Tells it apart from its siblings in a list, so it keeps its state when they move. */
        key?: string,
        /** Classes of the UI's stylesheet (styles.json), space separated, with their `:hover` and `:pressed` looks. */
        cls?: string,
        /**
         * Its style: `{ padding: 8, backgroundColor: "#223" }`, or a list of them, later ones winning (`[styles.card,
         * chosen ? styles.chosen : null]`).
         */
        style?,
    };

    /**
     * A picture.
     *
     * @param source A texture's path, or a sprite ("ui/hud::panel").
     */
    public function image(source: string, { key = "", cls = "", style = null }: ImageProps): Tag
    {
        const made = Box("image", key, cls, style, null);
        return made.prop("source", source);
    }

    /** What `scroll` takes. */
    public type ScrollProps = {
        /** Tells it apart from its siblings in a list, so it keeps its state when they move. */
        key?: string,
        /** Classes of the UI's stylesheet (styles.json), space separated, with their `:hover` and `:pressed` looks. */
        cls?: string,
        /**
         * Its style: `{ padding: 8, backgroundColor: "#223" }`, or a list of them, later ones winning (`[styles.card,
         * chosen ? styles.chosen : null]`).
         */
        style?,
        /** Scrolls across. */
        horizontal?: bool,
        /** Scrolls down (true). */
        vertical?: bool,
        /** Scrolled: `{ x, y }`. */
        onScroll?: Events.HandlerOf,
        /** What is inside it. */
        children?: any[],
    };

    /** A box that scrolls its content (give it a height). */
    public function scroll({
        key = "", cls = "", style = null, horizontal = false, vertical = true, onScroll = null, children = null,
    }: ScrollProps): Tag
    {
        const made = Box("scroll", key, cls, style, children);
        if (horizontal) { made.prop("horizontal", true); }
        if (!vertical) { made.prop("vertical", false); }
        if (onScroll != null) { made.prop("onScroll", onScroll); }
        return made;
    }

    /** What `ul` takes. */
    public type UlProps = {
        /** Tells it apart from its siblings in a list, so it keeps its state when they move. */
        key?: string,
        /** Classes of the UI's stylesheet (styles.json), space separated, with their `:hover` and `:pressed` looks. */
        cls?: string,
        /**
         * Its style: `{ padding: 8, backgroundColor: "#223" }`, or a list of them, later ones winning (`[styles.card,
         * chosen ? styles.chosen : null]`).
         */
        style?,
        /** What is inside it. */
        children?: any[],
    };

    /** A list. */
    public function ul({ key = "", cls = "", style = null, children = null }: UlProps): Tag
    {
        return Box("ul", key, cls, style, children);
    }

    /** What `li` takes. */
    public type LiProps = {
        /** Tells it apart from its siblings in a list, so it keeps its state when they move. */
        key?: string,
        /** Classes of the UI's stylesheet (styles.json), space separated, with their `:hover` and `:pressed` looks. */
        cls?: string,
        /**
         * Its style: `{ padding: 8, backgroundColor: "#223" }`, or a list of them, later ones winning (`[styles.card,
         * chosen ? styles.chosen : null]`).
         */
        style?,
        /** Shown chosen. */
        selected?: bool,
        /** Clicked or tapped: `{ x, y, localX, localY, button }`. */
        onClick?: Events.HandlerOf,
        /** What is inside it. */
        children?: any[],
    };

    /** An item of a list. */
    public function li({
        key = "", cls = "", style = null, selected = false, onClick = null, children = null,
    }: LiProps): Tag
    {
        const made = Box("li", key, cls, style, children);
        if (selected) { made.prop("selected", true); }
        if (onClick != null) { made.prop("onClick", onClick); }
        return made;
    }

    /** What `h1` takes. */
    public type H1Props = {
        /** Tells it apart from its siblings in a list, so it keeps its state when they move. */
        key?: string,
        /** Classes of the UI's stylesheet (styles.json), space separated, with their `:hover` and `:pressed` looks. */
        cls?: string,
        /** What is inside it. */
        children?: any[],
    };

    /** A heading. */
    public function h1({ key = "", cls = "", children = null }: H1Props): Tag { return Box("h1", key, cls, null, children); }

    /** What `h2` takes. */
    public type H2Props = {
        /** Tells it apart from its siblings in a list, so it keeps its state when they move. */
        key?: string,
        /** Classes of the UI's stylesheet (styles.json), space separated, with their `:hover` and `:pressed` looks. */
        cls?: string,
        /** What is inside it. */
        children?: any[],
    };

    /** A smaller heading. */
    public function h2({ key = "", cls = "", children = null }: H2Props): Tag { return Box("h2", key, cls, null, children); }

    /** What `h3` takes. */
    public type H3Props = {
        /** Tells it apart from its siblings in a list, so it keeps its state when they move. */
        key?: string,
        /** Classes of the UI's stylesheet (styles.json), space separated, with their `:hover` and `:pressed` looks. */
        cls?: string,
        /** What is inside it. */
        children?: any[],
    };

    /** A yet smaller heading. */
    public function h3({ key = "", cls = "", children = null }: H3Props): Tag { return Box("h3", key, cls, null, children); }

    /** What `hr` takes. */
    public type HrProps = {
        /** Tells it apart from its siblings in a list, so it keeps its state when they move. */
        key?: string,
        /** Classes of the UI's stylesheet (styles.json), space separated, with their `:hover` and `:pressed` looks. */
        cls?: string,
    };

    /** A line across. */
    public function hr({ key = "", cls = "" }: HrProps): Tag { return Box("hr", key, cls, null, null); }

    /** What `fragment` takes. */
    public type FragmentProps = {
        /** Tells it apart from its siblings in a list, so it keeps its state when they move. */
        key?: string,
        /** What is inside it. */
        children?: any[],
    };

    /** Several things with nothing around them: `<>...</>` */
    public function fragment({ key = "", children = null }: FragmentProps): Tag
    {
        const made = new Tag(Element.fragment, key);
        made.children = Element.kids(children);
        return made;
    }

    /**
     * What a `Dock` wraps each of its panels in.
     *
     * @param area Its area.
     * @param name The panel's name.
     * @param shown Whether it is shown.
     * @param child What it shows.
     * @returns The panel.
     */
    public function panel(area: string, name: string, shown: bool, child: Tag): Tag
    {
        const made = new Tag("panel", name);
        made.prop("area", area).prop("name", name).prop("shown", shown);
        made.children = new List<Tag> { child };
        return made;
    }
}
