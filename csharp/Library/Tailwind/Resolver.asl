module Tailwind
{
    import { List, Map } from System.Collections;
    import { Math } from System;

    // The utilities that are always the same style, `class: property value; property value`. A value that reads as a
    // number is one (pixels, or a count for opacity, flex and the like); `-` is an empty utility (known, nothing to set).
    const fixedText = """
block: display block
inline-block: display inline-block
inline: display inline
flex: display flex
inline-flex: display inline-flex
grid: display grid
inline-grid: display inline-grid
hidden: display none
static: position static
relative: position relative
absolute: position absolute
fixed: position fixed
sticky: position sticky
visible: visibility visible
invisible: visibility hidden
collapse: visibility collapse
box-border: boxSizing border-box
box-content: boxSizing content-box
overflow-auto: overflow auto
overflow-hidden: overflow hidden
overflow-visible: overflow visible
overflow-scroll: overflow scroll
overflow-clip: overflow hidden
overflow-x-auto: overflowX auto
overflow-x-hidden: overflowX hidden
overflow-x-visible: overflowX visible
overflow-x-scroll: overflowX scroll
overflow-y-auto: overflowY auto
overflow-y-hidden: overflowY hidden
overflow-y-visible: overflowY visible
overflow-y-scroll: overflowY scroll
object-contain: objectFit contain
object-cover: objectFit cover
object-fill: objectFit fill
object-none: objectFit none
object-scale-down: objectFit scale-down
flex-row: flexDirection row
flex-row-reverse: flexDirection row-reverse
flex-col: flexDirection column
flex-col-reverse: flexDirection column-reverse
flex-wrap: flexWrap wrap
flex-wrap-reverse: flexWrap wrap-reverse
flex-nowrap: flexWrap nowrap
flex-1: flexGrow 1; flexShrink 1; flexBasis 0%
flex-auto: flexGrow 1; flexShrink 1; flexBasis auto
flex-initial: flexGrow 0; flexShrink 1; flexBasis auto
flex-none: flexGrow 0; flexShrink 0; flexBasis auto
grow: flexGrow 1
grow-0: flexGrow 0
flex-grow: flexGrow 1
flex-grow-0: flexGrow 0
shrink: flexShrink 1
shrink-0: flexShrink 0
flex-shrink: flexShrink 1
flex-shrink-0: flexShrink 0
items-start: alignItems flex-start
items-end: alignItems flex-end
items-center: alignItems center
items-baseline: alignItems baseline
items-stretch: alignItems stretch
justify-normal: justifyContent normal
justify-start: justifyContent flex-start
justify-end: justifyContent flex-end
justify-center: justifyContent center
justify-between: justifyContent space-between
justify-around: justifyContent space-around
justify-evenly: justifyContent space-evenly
justify-stretch: justifyContent stretch
content-normal: alignContent normal
content-start: alignContent flex-start
content-end: alignContent flex-end
content-center: alignContent center
content-between: alignContent space-between
content-around: alignContent space-around
content-evenly: alignContent space-evenly
content-stretch: alignContent stretch
content-baseline: alignContent baseline
self-auto: alignSelf auto
self-start: alignSelf flex-start
self-end: alignSelf flex-end
self-center: alignSelf center
self-stretch: alignSelf stretch
self-baseline: alignSelf baseline
justify-items-start: justifyItems start
justify-items-end: justifyItems end
justify-items-center: justifyItems center
justify-items-stretch: justifyItems stretch
justify-self-auto: justifySelf auto
justify-self-start: justifySelf start
justify-self-end: justifySelf end
justify-self-center: justifySelf center
justify-self-stretch: justifySelf stretch
place-content-center: placeContent center
place-content-start: placeContent start
place-content-end: placeContent end
place-content-between: placeContent space-between
place-content-around: placeContent space-around
place-content-evenly: placeContent space-evenly
place-content-stretch: placeContent stretch
place-items-start: placeItems start
place-items-end: placeItems end
place-items-center: placeItems center
place-items-stretch: placeItems stretch
place-items-baseline: placeItems baseline
place-self-auto: placeSelf auto
place-self-start: placeSelf start
place-self-end: placeSelf end
place-self-center: placeSelf center
place-self-stretch: placeSelf stretch
grid-flow-row: gridAutoFlow row
grid-flow-col: gridAutoFlow column
grid-flow-dense: gridAutoFlow dense
grid-flow-row-dense: gridAutoFlow row dense
grid-flow-col-dense: gridAutoFlow column dense
auto-cols-auto: gridAutoColumns auto
auto-cols-min: gridAutoColumns min-content
auto-cols-max: gridAutoColumns max-content
auto-cols-fr: gridAutoColumns minmax(0, 1fr)
auto-rows-auto: gridAutoRows auto
auto-rows-min: gridAutoRows min-content
auto-rows-max: gridAutoRows max-content
auto-rows-fr: gridAutoRows minmax(0, 1fr)
col-auto: gridColumn auto
col-span-full: gridColumn 1 / -1
row-auto: gridRow auto
row-span-full: gridRow 1 / -1
grid-cols-none: gridTemplateColumns none
grid-rows-none: gridTemplateRows none
italic: fontStyle italic
not-italic: fontStyle normal
uppercase: textTransform uppercase
lowercase: textTransform lowercase
capitalize: textTransform capitalize
normal-case: textTransform none
underline: textDecorationLine underline
overline: textDecorationLine overline
line-through: textDecorationLine line-through
no-underline: textDecorationLine none
decoration-solid: textDecorationStyle solid
decoration-double: textDecorationStyle double
decoration-dotted: textDecorationStyle dotted
decoration-dashed: textDecorationStyle dashed
decoration-wavy: textDecorationStyle wavy
truncate: overflow hidden; textOverflow ellipsis; whiteSpace nowrap
text-ellipsis: textOverflow ellipsis
text-clip: textOverflow clip
text-left: textAlign left
text-center: textAlign center
text-right: textAlign right
text-justify: textAlign justify
text-start: textAlign start
text-end: textAlign end
text-wrap: whiteSpace normal
text-nowrap: whiteSpace nowrap
text-balance: whiteSpace normal
text-pretty: whiteSpace normal
whitespace-normal: whiteSpace normal
whitespace-nowrap: whiteSpace nowrap
whitespace-pre: whiteSpace pre
whitespace-pre-line: whiteSpace pre-line
whitespace-pre-wrap: whiteSpace pre-wrap
whitespace-break-spaces: whiteSpace break-spaces
break-normal: overflowWrap normal; wordBreak normal
break-words: overflowWrap break-word
break-all: wordBreak break-all
break-keep: wordBreak keep-all
line-clamp-none: lineClamp 0
align-baseline: verticalAlign baseline
align-top: verticalAlign top
align-middle: verticalAlign middle
align-bottom: verticalAlign bottom
align-text-top: verticalAlign text-top
align-text-bottom: verticalAlign text-bottom
align-sub: verticalAlign sub
align-super: verticalAlign super
normal-nums: fontVariantNumeric normal
ordinal: fontVariantNumeric ordinal
slashed-zero: fontVariantNumeric slashed-zero
lining-nums: fontVariantNumeric lining-nums
oldstyle-nums: fontVariantNumeric oldstyle-nums
proportional-nums: fontVariantNumeric proportional-nums
tabular-nums: fontVariantNumeric tabular-nums
diagonal-fractions: fontVariantNumeric diagonal-fractions
stacked-fractions: fontVariantNumeric stacked-fractions
list-none: listStyleType none
list-disc: listStyleType disc
list-decimal: listStyleType decimal
list-inside: listStylePosition inside
list-outside: listStylePosition outside
select-none: userSelect none
select-text: userSelect text
select-all: userSelect all
select-auto: userSelect auto
pointer-events-none: pointerEvents none
pointer-events-auto: pointerEvents auto
border-solid: borderStyle solid
border-dashed: borderStyle dashed
border-dotted: borderStyle dotted
border-double: borderStyle double
border-hidden: borderStyle hidden
border-none: borderStyle none
outline-none: outlineStyle none
outline: outlineStyle solid
outline-dashed: outlineStyle dashed
outline-dotted: outlineStyle dotted
outline-double: outlineStyle double
bg-clip-border: backgroundClip border-box
bg-clip-padding: backgroundClip padding-box
bg-clip-content: backgroundClip content-box
bg-clip-text: backgroundClip text
scroll-smooth: scrollBehavior smooth
scroll-auto: scrollBehavior auto
transform-none: transform none
order-first: order -9999
order-last: order 9999
order-none: order 0
aspect-auto: aspectRatio auto
aspect-square: aspectRatio 1
aspect-video: aspectRatio 1.7777777777777777
transform: -
transform-gpu: -
transform-cpu: -
antialiased: -
subpixel-antialiased: -
isolate: -
isolation-auto: -
""";

    // A side's properties: what `p-4` (all four), `px-4` (left and right) ... set
    const sides = new Map<string, string[]> {
        ["p"] = ["paddingTop", "paddingRight", "paddingBottom", "paddingLeft"],
        ["px"] = ["paddingLeft", "paddingRight"],
        ["py"] = ["paddingTop", "paddingBottom"],
        ["pt"] = ["paddingTop"],
        ["pr"] = ["paddingRight"],
        ["pb"] = ["paddingBottom"],
        ["pl"] = ["paddingLeft"],
        ["ps"] = ["paddingLeft"],
        ["pe"] = ["paddingRight"],
        ["m"] = ["marginTop", "marginRight", "marginBottom", "marginLeft"],
        ["mx"] = ["marginLeft", "marginRight"],
        ["my"] = ["marginTop", "marginBottom"],
        ["mt"] = ["marginTop"],
        ["mr"] = ["marginRight"],
        ["mb"] = ["marginBottom"],
        ["ml"] = ["marginLeft"],
        ["ms"] = ["marginLeft"],
        ["me"] = ["marginRight"],
        ["inset"] = ["top", "right", "bottom", "left"],
        ["inset-x"] = ["left", "right"],
        ["inset-y"] = ["top", "bottom"],
        ["top"] = ["top"],
        ["right"] = ["right"],
        ["bottom"] = ["bottom"],
        ["left"] = ["left"],
        ["start"] = ["left"],
        ["end"] = ["right"],
        ["gap"] = ["rowGap", "columnGap"],
        ["gap-x"] = ["columnGap"],
        ["gap-y"] = ["rowGap"],
        ["space-x"] = ["columnGap"],
        ["space-y"] = ["rowGap"],
        ["basis"] = ["flexBasis"],
        ["indent"] = ["textIndent"],
        ["w"] = ["width"],
        ["h"] = ["height"],
        ["size"] = ["width", "height"],
        ["min-w"] = ["minWidth"],
        ["min-h"] = ["minHeight"],
        ["max-w"] = ["maxWidth"],
        ["max-h"] = ["maxHeight"],
    };

    // The border's sides, and the corners of each rounded-* side
    const borderSides = new Map<string, string[]> {
        ["border"] = ["Top", "Right", "Bottom", "Left"],
        ["border-x"] = ["Left", "Right"],
        ["border-y"] = ["Top", "Bottom"],
        ["border-t"] = ["Top"],
        ["border-r"] = ["Right"],
        ["border-b"] = ["Bottom"],
        ["border-l"] = ["Left"],
        ["border-s"] = ["Left"],
        ["border-e"] = ["Right"],
    };
    const corners = new Map<string, string[]> {
        ["rounded"] = ["TopLeft", "TopRight", "BottomRight", "BottomLeft"],
        ["rounded-t"] = ["TopLeft", "TopRight"],
        ["rounded-r"] = ["TopRight", "BottomRight"],
        ["rounded-b"] = ["BottomRight", "BottomLeft"],
        ["rounded-l"] = ["TopLeft", "BottomLeft"],
        ["rounded-s"] = ["TopLeft", "BottomLeft"],
        ["rounded-e"] = ["TopRight", "BottomRight"],
        ["rounded-tl"] = ["TopLeft"],
        ["rounded-tr"] = ["TopRight"],
        ["rounded-br"] = ["BottomRight"],
        ["rounded-bl"] = ["BottomLeft"],
        ["rounded-ss"] = ["TopLeft"],
        ["rounded-se"] = ["TopRight"],
        ["rounded-es"] = ["BottomLeft"],
        ["rounded-ee"] = ["BottomRight"],
    };

    // The heads a value follows (`text` in `text-lg`): the rest of a class is known only by its whole name
    const heads = new List<string> {
        "p", "px", "py", "pt", "pr", "pb", "pl", "ps", "pe", "m", "mx", "my", "mt", "mr", "mb", "ml", "ms", "me",
        "inset", "inset-x", "inset-y", "top", "right", "bottom", "left", "start", "end", "gap", "gap-x", "gap-y",
        "space-x", "space-y", "basis", "indent", "w", "h", "size", "min-w", "min-h", "max-w", "max-h",
        "z", "order", "opacity", "grid-cols", "grid-rows", "col-span", "col-start", "col-end", "row-span", "row-start",
        "row-end", "aspect", "flex", "grow", "shrink", "font", "text", "leading", "tracking", "bg", "border", "border-x",
        "border-y", "border-t", "border-r", "border-b", "border-l", "border-s", "border-e", "rounded", "rounded-t",
        "rounded-r", "rounded-b", "rounded-l", "rounded-s", "rounded-e", "rounded-tl", "rounded-tr", "rounded-br",
        "rounded-bl", "rounded-ss", "rounded-se", "rounded-es", "rounded-ee", "outline", "outline-offset", "ring",
        "ring-offset", "shadow", "blur", "backdrop-blur", "scale", "scale-x", "scale-y", "rotate", "translate-x",
        "translate-y", "skew-x", "skew-y", "origin", "cursor", "line-clamp", "decoration", "underline-offset", "caret",
        "accent",
    };

    // The states a variant puts a class in, by the variant
    const states = new Map<string, string> {
        ["hover"] = "hover", ["active"] = "pressed", ["pressed"] = "pressed", ["focus"] = "focus",
        ["focus-visible"] = "focus", ["focus-within"] = "focus", ["disabled"] = "disabled",
    };

    let fixed: Map<string, any> = null;

    /** What a className resolves to as it is worked out: one state's style, its transform and shadow parts kept apart until the end. */
    internal class Built
    {
        /** The style made so far. */
        public style: any = {};

        /** How many properties it has. */
        public size = 0;

        /** translate-x's value. */
        public translateX: string = null;

        /** translate-y's value. */
        public translateY: string = null;

        /** rotate's angle. */
        public rotate: string = null;

        /** skew-x's angle. */
        public skewX: string = null;

        /** skew-y's angle. */
        public skewY: string = null;

        /** scale-x's value. */
        public scaleX: string = null;

        /** scale-y's value. */
        public scaleY: string = null;

        /** The shadow (CSS box-shadow). */
        public shadow: string = null;

        /** The shadow's colour, when one was given. */
        public shadowColor: string = null;

        /** The ring's width (-1: none). */
        public ring = -1.0;

        /** The ring's colour. */
        public ringColor: string = null;

        /** Whether the ring is inside the box. */
        public ringInset = false;

        /** How far out the ring is. */
        public ringOffset = 0.0;

        /** The colour between the box and the ring. */
        public ringOffsetColor: string = null;

        /**
         * @param property A style property.
         * @param value Its value.
         */
        public function put(property: string, value: any) { self.style[property] = value; self.size = self.size + 1; }

        /**
         * The style, its transform and shadows written out; null when nothing was set.
         *
         * @returns The style, or null.
         */
        public function finish(): any
        {
            const moves = new List<string>();
            if (self.translateX != null || self.translateY != null)
            {
                moves.add("translateX(" + (self.translateX ?? "0px") + ")");
                moves.add("translateY(" + (self.translateY ?? "0px") + ")");
            }
            if (self.rotate != null) { moves.add("rotate(" + self.rotate + ")"); }
            if (self.skewX != null) { moves.add("skewX(" + self.skewX + ")"); }
            if (self.skewY != null) { moves.add("skewY(" + self.skewY + ")"); }
            if (self.scaleX != null) { moves.add("scaleX(" + self.scaleX + ")"); }
            if (self.scaleY != null) { moves.add("scaleY(" + self.scaleY + ")"); }
            if (moves.count() > 0) { self.put("transform", string.join(" ", moves)); }

            const layers = new List<string>();
            if (self.ring >= 0.0)
            {
                const inset = self.ringInset ? "inset " : "";
                const color = self.ringColor ?? "rgba(59, 130, 246, 0.5)";
                if (self.ringOffset > 0.0 && !self.ringInset)
                {
                    layers.add("0 0 0 " + Resolver.number(self.ringOffset) + "px " + (self.ringOffsetColor ?? "#ffffff"));
                }
                layers.add(inset + "0 0 0 " + Resolver.number(self.ring + (self.ringInset ? 0.0 : self.ringOffset)) + "px " + color);
            }
            if (self.shadow != null && self.shadow != "none")
            {
                layers.add(self.shadowColor == null ? self.shadow : Resolver.recolor(self.shadow, self.shadowColor));
            }
            if (layers.count() > 0) { self.put("boxShadow", string.join(", ", layers)); }
            else if (self.shadow == "none") { self.put("boxShadow", "none"); }
            return self.size == 0 ? null : self.style;
        }
    }

    /** Classes to styles. Not for apps: Tailwind.styles uses it. */
    internal static class Resolver
    {
        /**
         * Every class of a className, each into the style of its state (its variants that do not hold now left out).
         *
         * @param classes The className.
         * @returns The styles.
         */
        public static function resolve(classes: string): TailwindStyles
        {
            if (fixed == null) { fixed = Resolver.parseFixed(); }
            const base = new Built();
            const hover = new Built();
            const pressed = new Built();
            const focus = new Built();
            const disabled = new Built();
            const missed = new List<string>();
            foreach (const part in classes.split(" "))
            {
                const name = part.trim();
                if (name.length == 0) { continue; }
                const pieces = Resolver.variants(name);
                let target = base;
                let holds = true;
                let known = true;
                for (let i = 0; i < pieces.count() - 1; i++)
                {
                    const variant = pieces.get(i);
                    if (states.has(variant))
                    {
                        const state = states.get(variant);
                        target = state == "hover" ? hover : state == "pressed" ? pressed : state == "focus" ? focus : disabled;
                        continue;
                    }
                    const answer = Resolver.holds(variant);
                    if (answer < 0) { known = false; break; }
                    if (answer == 0) { holds = false; }
                }
                if (!known) { missed.add(name); continue; }
                if (!Resolver.apply(target, pieces.get(pieces.count() - 1), holds)) { missed.add(name); }
            }
            return {
                style: base.finish(), hoverStyle: hover.finish(), pressedStyle: pressed.finish(),
                focusedStyle: focus.finish(), disabledStyle: disabled.finish(), unknown: missed.toArray(),
            };
        }

        // A class's variants and then its utility: split at the colons outside brackets
        private static function variants(name: string): List<string>
        {
            const made = new List<string>();
            let depth = 0;
            let from = 0;
            for (let i = 0; i < name.length; i++)
            {
                const c = name[i];
                if (c == '[') { depth = depth + 1; }
                else if (c == ']') { depth = depth - 1; }
                else if (c == ':' && depth == 0)
                {
                    made.add(name.substring(from, i - from));
                    from = i + 1;
                }
            }
            made.add(name.substring(from));
            return made;
        }

        // Whether a variant holds now: 1 it does, 0 it does not, -1 no such variant
        private static function holds(variant: string): int
        {
            const screens = Tailwind.theme.screens;
            if (screens.has(variant)) { return Tailwind.width >= screens.get(variant) ? 1 : 0; }
            if (variant.startsWith("max-") && screens.has(variant.substring(4)))
            {
                return Tailwind.width < screens.get(variant.substring(4)) ? 1 : 0;
            }
            if (variant.startsWith("min-[") || variant.startsWith("max-["))
            {
                const bound = Resolver.pixels(variant.substring(5, variant.length - 6));
                return (variant.startsWith("min") ? Tailwind.width >= bound : Tailwind.width < bound) ? 1 : 0;
            }
            const platform = Tailwind.platform;
            if (variant == "dark") { return Tailwind.colorScheme == "dark" ? 1 : 0; }
            if (variant == "light") { return Tailwind.colorScheme != "dark" ? 1 : 0; }
            if (variant == "portrait") { return Tailwind.width <= Tailwind.height ? 1 : 0; }
            if (variant == "landscape") { return Tailwind.width > Tailwind.height ? 1 : 0; }
            if (variant == "motion-reduce") { return Tailwind.reduceMotion ? 1 : 0; }
            if (variant == "motion-safe") { return Tailwind.reduceMotion ? 0 : 1; }
            if (variant == "native") { return platform == "ios" || platform == "android" ? 1 : 0; }
            if (variant == "ios" || variant == "android" || variant == "windows" || variant == "macos" || variant == "linux" || variant == "web")
            {
                return platform == variant ? 1 : 0;
            }
            return -1;
        }

        // One utility into a style: whether it was one
        private static function apply(b: Built, written: string, holds: bool): bool
        {
            let u = written;
            if (u.startsWith("!")) { u = u.substring(1); }
            if (u.endsWith("!")) { u = u.substring(0, u.length - 1); }
            // Inside a variant that does not hold: known, nothing set
            const into = holds ? b : new Built();

            if (fixed.has(u))
            {
                const fragment: any = fixed.get(u);
                foreach (const key in Object.keys(fragment)) { into.put(key, fragment[key]); }
                return true;
            }
            if (u == "container")
            {
                into.put("width", "100%");
                let widest = 0.0;
                foreach (const entry in Tailwind.theme.screens) { if (Tailwind.width >= entry.value && entry.value > widest) { widest = entry.value; } }
                if (widest > 0.0) { into.put("maxWidth", widest); }
                return true;
            }
            // An arbitrary property: [aspect-ratio:3/2]
            if (u.startsWith("[") && u.endsWith("]") && u.indexOf(":") > 0)
            {
                const inner = u.substring(1, u.length - 2);
                const colon = inner.indexOf(":");
                into.put(Resolver.camel(inner.substring(0, colon)), Resolver.length(inner.substring(colon + 1).replace("_", " ")));
                return true;
            }

            const negative = u.startsWith("-");
            const body = negative ? u.substring(1) : u;
            // The head the value follows: the longest one of the known heads (`border-t` before `border`)
            for (let i = body.length; i > 0; i--)
            {
                if (i < body.length && body[i] != '-') { continue; }
                const head = body.substring(0, i);
                if (!heads.contains(head)) { continue; }
                const value = i < body.length ? body.substring(i + 1) : "";
                if (Resolver.valued(into, head, value, negative)) { return true; }
            }
            return false;
        }

        // A head and its value (`text`, `lg`): whether it made sense
        private static function valued(b: Built, head: string, value: string, negative: bool): bool
        {
            const theme = Tailwind.theme;
            if (sides.has(head))
            {
                const amount = Resolver.size(head, value, negative);
                if (amount == null) { return false; }
                foreach (const property in sides.get(head)) { b.put(property, amount); }
                return true;
            }
            if (borderSides.has(head))
            {
                if (value.length == 0) { foreach (const side in borderSides.get(head)) { b.put("border" + side + "Width", 1); } return true; }
                const width = Resolver.isArbitrary(value) ? Resolver.length(Resolver.inner(value)) : Resolver.whole(value);
                if (width != null && !Resolver.isColor(value))
                {
                    foreach (const side in borderSides.get(head)) { b.put("border" + side + "Width", width); }
                    return true;
                }
                const color = Resolver.color(value);
                if (color == null) { return false; }
                foreach (const side in borderSides.get(head)) { b.put("border" + side + "Color", color); }
                return true;
            }
            if (corners.has(head))
            {
                let radius: any = null;
                if (theme.radii.has(value)) { radius = theme.radii.get(value); }
                else if (Resolver.isArbitrary(value)) { radius = Resolver.length(Resolver.inner(value)); }
                if (radius == null) { return false; }
                // All four as one: what a shadow and a ring follow too
                if (head == "rounded") { b.put("borderRadius", radius); return true; }
                foreach (const corner in corners.get(head)) { b.put("border" + corner + "Radius", radius); }
                return true;
            }
            if (head == "z" || head == "order")
            {
                if (value == "auto") { b.put("zIndex", "auto"); return head == "z"; }
                const n = Resolver.whole(value);
                if (n == null) { return false; }
                b.put(head == "z" ? "zIndex" : "order", negative ? -n : n);
                return true;
            }
            if (head == "opacity")
            {
                const n = Resolver.fraction100(value);
                if (n == null) { return false; }
                b.put("opacity", n);
                return true;
            }
            if (head == "grid-cols" || head == "grid-rows")
            {
                const property = head == "grid-cols" ? "gridTemplateColumns" : "gridTemplateRows";
                if (Resolver.isArbitrary(value)) { b.put(property, Resolver.inner(value)); return true; }
                const n = Resolver.whole(value);
                if (n == null) { return false; }
                b.put(property, "repeat(" + n + ", minmax(0, 1fr))");
                return true;
            }
            if (head == "col-span" || head == "row-span")
            {
                const n = Resolver.whole(value);
                if (n == null) { return false; }
                b.put(head == "col-span" ? "gridColumn" : "gridRow", "span " + n + " / span " + n);
                return true;
            }
            if (head == "col-start" || head == "col-end" || head == "row-start" || head == "row-end")
            {
                const property = head == "col-start" ? "gridColumnStart" : head == "col-end" ? "gridColumnEnd" : head == "row-start" ? "gridRowStart" : "gridRowEnd";
                if (value == "auto") { b.put(property, "auto"); return true; }
                const n = Resolver.whole(value);
                if (n == null) { return false; }
                b.put(property, n);
                return true;
            }
            if (head == "aspect")
            {
                if (!Resolver.isArbitrary(value)) { return false; }
                const ratio = Resolver.ratio(Resolver.inner(value));
                if (ratio == null) { return false; }
                b.put("aspectRatio", ratio);
                return true;
            }
            if (head == "flex")
            {
                if (!Resolver.isArbitrary(value)) { return false; }
                b.put("flex", Resolver.inner(value));
                return true;
            }
            if (head == "grow" || head == "shrink")
            {
                const n = Resolver.amount(value, false);
                if (n == null || !Resolver.isArbitrary(value) && Resolver.whole(value) == null) { return false; }
                b.put(head == "grow" ? "flexGrow" : "flexShrink", Resolver.isArbitrary(value) ? n : Resolver.whole(value));
                return true;
            }
            if (head == "font")
            {
                if (theme.fontWeights.has(value)) { b.put("fontWeight", theme.fontWeights.get(value)); return true; }
                if (theme.fontFamilies.has(value)) { b.put("fontFamily", theme.fontFamilies.get(value)); return true; }
                if (!Resolver.isArbitrary(value)) { return false; }
                const inside = Resolver.inner(value);
                const weight = Resolver.whole(inside);
                if (weight != null) { b.put("fontWeight", weight); } else { b.put("fontFamily", inside); }
                return true;
            }
            if (head == "text") { return Resolver.text(b, value); }
            if (head == "leading")
            {
                if (theme.leading.has(value)) { b.put("lineHeight", Resolver.number(theme.leading.get(value))); return true; }
                const height = Resolver.amount(value, false);
                if (height == null) { return false; }
                b.put("lineHeight", height);
                return true;
            }
            if (head == "tracking")
            {
                if (theme.tracking.has(value))
                {
                    const em = theme.tracking.get(value) * (negative ? -1.0 : 1.0);
                    b.put("letterSpacing", Resolver.number(em) + "em");
                    return true;
                }
                if (!Resolver.isArbitrary(value)) { return false; }
                b.put("letterSpacing", Resolver.length(Resolver.inner(value)));
                return true;
            }
            if (head == "bg" || head == "caret" || head == "accent" || head == "decoration" && Resolver.isColor(value))
            {
                const color = Resolver.color(value);
                if (color == null) { return false; }
                b.put(head == "bg" ? "backgroundColor" : head == "caret" ? "caretColor" : head == "accent" ? "accentColor" : "textDecorationColor", color);
                return true;
            }
            if (head == "decoration" || head == "underline-offset")
            {
                const property = head == "decoration" ? "textDecorationThickness" : "textUnderlineOffset";
                if (value == "auto" || value == "from-font") { b.put(property, value); return true; }
                const n = Resolver.isArbitrary(value) ? Resolver.length(Resolver.inner(value)) : Resolver.whole(value);
                if (n == null) { return false; }
                b.put(property, n);
                return true;
            }
            if (head == "outline")
            {
                if (Resolver.isColor(value)) { b.put("outlineColor", Resolver.color(value)); return true; }
                const width = Resolver.isArbitrary(value) ? Resolver.length(Resolver.inner(value)) : Resolver.whole(value);
                if (width == null) { return false; }
                b.put("outlineWidth", width);
                return true;
            }
            if (head == "outline-offset" || head == "ring-offset")
            {
                if (head == "ring-offset" && Resolver.isColor(value)) { b.ringOffsetColor = Resolver.color(value); return true; }
                const width = Resolver.isArbitrary(value) ? Resolver.pixels(Resolver.inner(value)) : (double)(Resolver.whole(value) ?? -1);
                if (width < 0.0) { return false; }
                if (head == "outline-offset") { b.put("outlineOffset", width); } else { b.ringOffset = width; }
                return true;
            }
            if (head == "ring")
            {
                if (value.length == 0) { b.ring = 3.0; return true; }
                if (value == "inset") { b.ringInset = true; if (b.ring < 0.0) { b.ring = 3.0; } return true; }
                if (Resolver.isColor(value)) { b.ringColor = Resolver.color(value); return true; }
                const width = Resolver.isArbitrary(value) ? Resolver.pixels(Resolver.inner(value)) : (double)(Resolver.whole(value) ?? -1);
                if (width < 0.0) { return false; }
                b.ring = width;
                return true;
            }
            if (head == "shadow")
            {
                if (theme.shadows.has(value)) { b.shadow = theme.shadows.get(value); return true; }
                if (Resolver.isArbitrary(value) && !Resolver.isColor(value)) { b.shadow = Resolver.inner(value); return true; }
                const color = Resolver.color(value);
                if (color == null) { return false; }
                b.shadowColor = color;
                return true;
            }
            if (head == "blur" || head == "backdrop-blur")
            {
                let radius = -1.0;
                if (theme.blurs.has(value)) { radius = theme.blurs.get(value); }
                else if (Resolver.isArbitrary(value)) { radius = Resolver.pixels(Resolver.inner(value)); }
                if (radius < 0.0) { return false; }
                b.put(head == "blur" ? "filter" : "backdropFilter", "blur(" + Resolver.number(radius) + "px)");
                return true;
            }
            if (head == "scale" || head == "scale-x" || head == "scale-y")
            {
                const n = Resolver.isArbitrary(value) ? Resolver.amount(value, false) : Resolver.fraction100(value);
                if (n == null) { return false; }
                const scale = Resolver.number((double)n * (negative ? -1.0 : 1.0));
                if (head != "scale-y") { b.scaleX = scale; }
                if (head != "scale-x") { b.scaleY = scale; }
                return true;
            }
            if (head == "rotate" || head == "skew-x" || head == "skew-y")
            {
                let angle: string = null;
                if (Resolver.isArbitrary(value)) { angle = Resolver.inner(value); }
                else if (Resolver.whole(value) != null) { angle = value + "deg"; }
                if (angle == null) { return false; }
                if (negative) { angle = "-" + angle; }
                if (head == "rotate") { b.rotate = angle; } else if (head == "skew-x") { b.skewX = angle; } else { b.skewY = angle; }
                return true;
            }
            if (head == "translate-x" || head == "translate-y")
            {
                const amount = Resolver.size("translate", value, negative);
                if (amount == null) { return false; }
                const text = amount is string written ? written : Resolver.number((double)amount) + "px";
                if (head == "translate-x") { b.translateX = text; } else { b.translateY = text; }
                return true;
            }
            if (head == "origin")
            {
                b.put("transformOrigin", Resolver.isArbitrary(value) ? Resolver.inner(value) : value.replace("-", " "));
                return true;
            }
            if (head == "cursor")
            {
                if (value.length == 0) { return false; }
                b.put("cursor", Resolver.isArbitrary(value) ? Resolver.inner(value) : value);
                return true;
            }
            if (head == "line-clamp")
            {
                const n = Resolver.whole(value);
                if (n == null) { return false; }
                b.put("lineClamp", n);
                return true;
            }
            return false;
        }

        // text-*: a size (with its line height after a slash), a colour, or an arbitrary one of them
        private static function text(b: Built, value: string): bool
        {
            const theme = Tailwind.theme;
            let size = value;
            let line = "";
            const slash = Resolver.slash(value);
            if (slash > 0) { size = value.substring(0, slash); line = value.substring(slash + 1); }
            if (theme.fontSizes.has(size))
            {
                b.put("fontSize", theme.fontSizes.get(size));
                if (line.length == 0) { b.put("lineHeight", theme.lineHeights.get(size)); }
                else if (theme.leading.has(line)) { b.put("lineHeight", Resolver.number(theme.leading.get(line))); }
                else
                {
                    const height = Resolver.amount(line, false);
                    if (height == null) { return false; }
                    b.put("lineHeight", height);
                }
                return true;
            }
            if (Resolver.isArbitrary(value) && !Resolver.isColor(value))
            {
                b.put("fontSize", Resolver.length(Resolver.inner(value)));
                return true;
            }
            const color = Resolver.color(value);
            if (color == null) { return false; }
            b.put("color", color);
            return true;
        }

        // ---- values ---------------------------------------------------------------------------------------------

        /**
         * A length of a spacing or sizing class: steps of 4 px, `px`, fractions, `full`, `screen`, `auto` and
         * the like, or arbitrary.
         *
         * @param head What it sizes (`w`, `max-w`, `p`...).
         * @param value Its value (`4`, `1/2`, `full`, `[37px]`).
         * @param negative Whether it is taken away (`-mt-2`).
         * @returns Pixels (a number), CSS text, or null when it is none.
         */
        public static function size(head: string, value: string, negative: bool): any
        {
            const theme = Tailwind.theme;
            const tall = head == "h" || head == "min-h" || head == "max-h" || head == "translate-y";
            if (value == "auto") { return negative ? null : "auto"; }
            if (value == "full") { return negative ? "-100%" : "100%"; }
            if (value == "screen" || value == "svh" || value == "lvh" || value == "dvh" || value == "svw" || value == "lvw" || value == "dvw")
            {
                return tall || value.endsWith("h") ? "100vh" : "100vw";
            }
            if (value == "min") { return "min-content"; }
            if (value == "max") { return "max-content"; }
            if (value == "fit") { return "fit-content"; }
            if (head == "max-w" || head == "max-h")
            {
                if (value == "none") { return "none"; }
                if (theme.maxWidths.has(value)) { return theme.maxWidths.get(value); }
                if (value.startsWith("screen-") && theme.screens.has(value.substring(7))) { return theme.screens.get(value.substring(7)); }
            }
            if (Resolver.isArbitrary(value))
            {
                const written = Resolver.length(Resolver.inner(value));
                if (!negative) { return written; }
                if (written is string text) { return "-" + text; }
                return -(double)written;
            }
            const slash = value.indexOf("/");
            if (slash > 0)
            {
                const over = Resolver.ratio(value);
                if (over == null) { return null; }
                return (negative ? "-" : "") + Resolver.number((double)over * 100.0) + "%";
            }
            const pixels = Resolver.amount(value, true);
            if (pixels == null) { return null; }
            return negative ? -(double)pixels : pixels;
        }

        /**
         * A colour by name, with its opacity after a slash: "blue-500", "black/50", "[#1a2b3c]", "brand/[0.3]".
         *
         * @param value The colour.
         * @returns CSS (`#rrggbb` or `rgba(...)`), or null when there is none of that name.
         */
        public static function color(value: string): string
        {
            let name = value;
            let alpha = -1.0;
            const slash = Resolver.slash(value);
            if (slash > 0)
            {
                name = value.substring(0, slash);
                const given = value.substring(slash + 1);
                const amount = Resolver.isArbitrary(given) ? Resolver.amount(given, false) : Resolver.fraction100(given);
                if (amount == null) { return null; }
                alpha = (double)amount;
            }
            let color: string = null;
            if (Resolver.isArbitrary(name)) { color = Resolver.inner(name); }
            else if (Tailwind.theme.colors.has(name)) { color = Tailwind.theme.colors.get(name); }
            if (color == null) { return null; }
            if (alpha < 0.0) { return color; }
            return Resolver.withAlpha(color, alpha);
        }

        /**
         * A shadow's colours replaced by one, as `shadow-*` colours do.
         *
         * @param shadow CSS box-shadow.
         * @param color The colour.
         * @returns The shadow in that colour.
         */
        public static function recolor(shadow: string, color: string): string
        {
            let made = "";
            let rest = shadow;
            while (true)
            {
                const open = rest.indexOf("rgba(");
                if (open < 0) { break; }
                const close = open + rest.substring(open).indexOf(")");
                made = made + rest.substring(0, open) + color;
                rest = rest.substring(close + 1);
            }
            return made + rest;
        }

        /**
         * A number as CSS writes it: 4, 0.5, -1.25.
         *
         * @param value The number.
         * @returns Its text.
         */
        public static function number(value: double): string
        {
            const whole = Math.round(value);
            if (Math.abs(value - whole) < 0.000001) { return "" + (long)whole; }
            return "" + value;
        }

        /**
         * A length in pixels: "16px", "1rem" (16), "12".
         *
         * @param text The length.
         * @returns Its pixels (0 when it is none).
         */
        public static function pixels(text: string): double
        {
            let written = text.trim();
            let scale = 1.0;
            if (written.endsWith("px")) { written = written.substring(0, written.length - 2); }
            else if (written.endsWith("rem")) { written = written.substring(0, written.length - 3); scale = 16.0; }
            else if (written.endsWith("em")) { written = written.substring(0, written.length - 2); scale = 16.0; }
            let n = 0.0;
            if (!double.tryParse(written, out n)) { return 0.0; }
            return n * scale;
        }

        // Pixels as a number when they are pixels; any other CSS length (50%, 2rem, 10vw) as it is written
        private static function length(text: string): any
        {
            let written = text.trim();
            if (written.endsWith("px")) { written = written.substring(0, written.length - 2); }
            let n = 0.0;
            if (double.tryParse(written, out n)) { return n; }
            return text.trim();
        }

        // A spacing step (`4` is 16 px, `0.5` 2 px, `px` 1) or the theme's own; arbitrary as it is (`spacing`: steps
        // only, else any number as it is)
        private static function amount(value: string, spacing: bool): any
        {
            if (Resolver.isArbitrary(value)) { return Resolver.length(Resolver.inner(value)); }
            if (Tailwind.theme.spacing.has(value)) { return Tailwind.theme.spacing.get(value); }
            let n = 0.0;
            if (!double.tryParse(value, out n) || n < 0.0) { return null; }
            return n * 4.0;
        }

        // A whole number written as one: 3, 12
        private static function whole(value: string): any
        {
            let n = 0;
            if (!int.tryParse(value, out n)) { return null; }
            return n;
        }

        // 0 to 100 as 0 to 1 (`opacity-50`), or arbitrary as it is (`opacity-[.67]`)
        private static function fraction100(value: string): any
        {
            if (Resolver.isArbitrary(value))
            {
                let given = 0.0;
                if (!double.tryParse(Resolver.inner(value), out given)) { return null; }
                return given;
            }
            let n = 0.0;
            if (!double.tryParse(value, out n) || n < 0.0) { return null; }
            return n / 100.0;
        }

        // "1/2", "16/9" as a number
        private static function ratio(value: string): any
        {
            const slash = value.indexOf("/");
            let top = 0.0;
            let bottom = 0.0;
            if (slash < 0) { return double.tryParse(value.trim(), out top) ? top : null; }
            if (!double.tryParse(value.substring(0, slash).trim(), out top) || !double.tryParse(value.substring(slash + 1).trim(), out bottom) || bottom == 0.0)
            {
                return null;
            }
            return top / bottom;
        }

        // Where an opacity's slash is, outside brackets; -1 when none
        private static function slash(value: string): int
        {
            let depth = 0;
            for (let i = value.length - 1; i >= 0; i--)
            {
                const c = value[i];
                if (c == ']') { depth = depth + 1; }
                else if (c == '[') { depth = depth - 1; }
                else if (c == '/' && depth == 0) { return i; }
            }
            return -1;
        }

        private static function isArbitrary(value: string): bool { return value.length > 2 && value.startsWith("[") && value.endsWith("]"); }

        // An arbitrary value's text, its underscores spaces
        private static function inner(value: string): string { return value.substring(1, value.length - 2).replace("_", " "); }

        // Whether a value names a colour: the theme's, or arbitrary text that is one (#hex, rgb(), hsl(), a name)
        private static function isColor(value: string): bool
        {
            const slash = Resolver.slash(value);
            const name = slash > 0 ? value.substring(0, slash) : value;
            if (Tailwind.theme.colors.has(name)) { return true; }
            if (!Resolver.isArbitrary(name)) { return false; }
            const inside = Resolver.inner(name);
            if (inside.startsWith("#") || inside.startsWith("rgb") || inside.startsWith("hsl") || inside.startsWith("color:")) { return true; }
            if (inside.length == 0 || char.isDigit(inside[0]) || inside[0] == '-' || inside[0] == '.') { return false; }
            return inside.indexOf("(") < 0;
        }

        // A colour with an opacity: #rgb and #rrggbb made rgba(), others as they are
        private static function withAlpha(color: string, alpha: double): string
        {
            if (!color.startsWith("#")) { return color; }
            let hex = color.substring(1);
            if (hex.length == 3) { hex = "" + hex[0] + hex[0] + hex[1] + hex[1] + hex[2] + hex[2]; }
            if (hex.length != 6) { return color; }
            return "rgba(" + Resolver.hexByte(hex, 0) + ", " + Resolver.hexByte(hex, 2) + ", " + Resolver.hexByte(hex, 4) + ", "
                + Resolver.number(alpha) + ")";
        }

        private static function hexByte(hex: string, at: int): int { return Resolver.hexDigit(hex[at]) * 16 + Resolver.hexDigit(hex[at + 1]); }

        private static function hexDigit(c: char): int
        {
            if (c >= '0' && c <= '9') { return (int)c - (int)'0'; }
            if (c >= 'a' && c <= 'f') { return (int)c - (int)'a' + 10; }
            if (c >= 'A' && c <= 'F') { return (int)c - (int)'A' + 10; }
            return 0;
        }

        // border-top-width as borderTopWidth
        private static function camel(name: string): string
        {
            let made = "";
            let upper = false;
            foreach (const c in name.trim())
            {
                if (c == '-') { upper = true; continue; }
                made = made + (upper ? char.toUpper(c) : c);
                upper = false;
            }
            return made;
        }

        // The fixed utilities, read once
        private static function parseFixed(): Map<string, any>
        {
            const made = new Map<string, any>();
            foreach (const line in fixedText.split("\n"))
            {
                const row = line.trim();
                if (row.length == 0) { continue; }
                const colon = row.indexOf(":");
                const fragment: any = {};
                const said = row.substring(colon + 1).trim();
                if (said != "-")
                {
                    foreach (const entry in said.split(";"))
                    {
                        const pair = entry.trim();
                        const space = pair.indexOf(" ");
                        const property = pair.substring(0, space);
                        const written = pair.substring(space + 1);
                        let n = 0.0;
                        if (double.tryParse(written, out n)) { fragment[property] = n; } else { fragment[property] = written; }
                    }
                }
                made.set(row.substring(0, colon), fragment);
            }
            return made;
        }
    }
}
