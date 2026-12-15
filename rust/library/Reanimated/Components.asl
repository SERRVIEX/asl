// Reanimated's Animated components: React Native's View, Text, Image and ScrollView taking animated styles in `style`
// (any element does: an animated style is a style), shared values right in the style (`style={{ opacity: fade }}`),
// `animatedProps`, and `entering`, `exiting` and `layout` animations.
//
//     import { Animated, useSharedValue, useAnimatedStyle, withSpring, FadeIn } from Reanimated;
//     <Animated.View entering={FadeIn} style={[styles.card, animated]}>...</Animated.View>
module Reanimated
{
    import { Tag, Components, Events, Surface, Commit, LiveStyle, Element } from React;
    import { useRef, useEffect, useLayoutEffect, useContext, Hooks } from React.Hooks;
    import { List } from System.Collections;

    /** What an Animated.View takes: a View's props, and how it comes, goes and moves. */
    public type AnimatedViewProps = React.Native.ViewProps & {
        entering?: LayoutAnimation, exiting?: LayoutAnimation, layout?: LayoutTransition, animatedProps?: AnimatedStyle,
        ref?: AnimatedRef,
    };

    /** What an Animated.Text takes. */
    public type AnimatedTextProps = {
        key?: string, style?, className?: string, cls?: string, numberOfLines?: int,
        entering?: LayoutAnimation, exiting?: LayoutAnimation, layout?: LayoutTransition, animatedProps?: AnimatedStyle,
        children?: any[],
    };

    /** What an Animated.Image takes. */
    public type AnimatedImageProps = {
        key?: string, style?, className?: string, cls?: string, source?: string, icon?: string, tintColor?: string,
        resizeMode?: string, imageType?: string,
        entering?: LayoutAnimation, exiting?: LayoutAnimation, layout?: LayoutTransition, animatedProps?: AnimatedStyle,
    };

    /** What an Animated.ScrollView takes. */
    public type AnimatedScrollViewProps = {
        key?: string, style?, className?: string, cls?: string, horizontal?: bool, contentContainerStyle?,
        contentContainerClassName?: string, focusGroup?: bool, showsVerticalScrollIndicator?: bool,
        showsHorizontalScrollIndicator?: bool, onScroll?: Events.HandlerOf, ref?: AnimatedRef,
        entering?: LayoutAnimation, exiting?: LayoutAnimation, layout?: LayoutTransition, children?: any[],
    };

    /** Reanimated's Animated: the components that take animated styles, props and layout animations. */
    public static class Animated
    {
        /**
         * A View whose style may hold animated styles and shared values; `entering`, `exiting` and `layout` animate it.
         *
         * @example
         * <Animated.View entering={FadeInUp} style={[styles.card, animated]} />
         */
        public static function View({
            key = "", style = null, className = "", cls = "", pointerEvents = "", anchor = "", entering = null, exiting = null,
            layout = null, animatedProps = null, onHoverIn = null, onHoverOut = null, onDragStart = null, onDrag = null,
            onDragEnd = null, touchAction = "", onMove = null, onWheel = null, onCancel = null, onLayout = null, ref = null,
            focusScope = false, focusable = false, onFocus = null, onBlur = null, onPointerDown = null, onPointerEnter = null,
            onPointerLeave = null, onPointerMove = null, onPointerUp = null, onTouchStart = null, onTouchMove = null,
            onTouchEnd = null, onStartShouldSetResponder = null, onStartShouldSetResponderCapture = null,
            onMoveShouldSetResponder = null, onMoveShouldSetResponderCapture = null, onResponderGrant = null,
            onResponderReject = null, onResponderStart = null, onResponderMove = null, onResponderEnd = null,
            onResponderRelease = null, onResponderTerminate = null, onResponderTerminationRequest = null, children = null,
        }: AnimatedViewProps): Tag
        {
            return Components.use("Animated.View", key, () => {
                const resolved = withRef(useInlineStyle(withProps(style, animatedProps)), ref);
                // Its ref measures it: told where layout put it
                let laid = onLayout;
                if (ref != null) { laid = (e: any) => { ref.laidOut(e); Events.deliver(onLayout, "onLayout", 0, e); }; }
                const config = useContext(layoutConfigs);
                const made = React.Native.View({ style: guarded(resolved, config, exiting), cls, className, pointerEvents, anchor,
                    onHoverIn, onHoverOut, onDragStart, onDrag, onDragEnd, touchAction, onMove, onWheel, onCancel, onLayout: laid,
                    focusScope, focusable, onFocus, onBlur, onPointerDown, onPointerEnter, onPointerLeave, onPointerMove, onPointerUp,
                    onTouchStart, onTouchMove, onTouchEnd, onStartShouldSetResponder, onStartShouldSetResponderCapture,
                    onMoveShouldSetResponder, onMoveShouldSetResponderCapture, onResponderGrant, onResponderReject, onResponderStart,
                    onResponderMove, onResponderEnd, onResponderRelease, onResponderTerminate, onResponderTerminationRequest, children });
                return moving(made, config, entering, exiting, layout);
            });
        }

        /**
         * A Text whose style and text may follow shared values (`animatedProps` with `text`).
         *
         * @example
         * <Animated.Text animatedProps={useAnimatedProps(() => ({ text: $"{Math.roundToInt(score.value)}" }))} />
         */
        public static function Text({
            key = "", style = null, className = "", cls = "", numberOfLines = 0, entering = null, exiting = null, layout = null,
            animatedProps = null, children = null,
        }: AnimatedTextProps): Tag
        {
            return Components.use("Animated.Text", key, () => {
                const resolved = useInlineStyle(withProps(style, animatedProps));
                const config = useContext(layoutConfigs);
                const made = React.Native.Text({ style: guarded(resolved, config, exiting), cls, className, numberOfLines, children });
                return moving(made, config, entering, exiting, layout);
            });
        }

        /** An Image whose style may follow shared values. */
        public static function Image({
            key = "", style = null, className = "", cls = "", source = "", icon = "", tintColor = "", resizeMode = "",
            imageType = "", entering = null, exiting = null, layout = null, animatedProps = null,
        }: AnimatedImageProps): Tag
        {
            return Components.use("Animated.Image", key, () => {
                const resolved = useInlineStyle(withProps(style, animatedProps));
                const config = useContext(layoutConfigs);
                const made = React.Native.Image({ style: guarded(resolved, config, exiting), cls, className, source, icon, tintColor,
                    resizeMode, imageType });
                return moving(made, config, entering, exiting, layout);
            });
        }

        /**
         * A ScrollView whose `onScroll` may be an animated scroll handler, and whose style may follow shared values.
         *
         * @example
         * <Animated.ScrollView onScroll={useAnimatedScrollHandler(e => { scrollY.value = e.contentOffset.y; })} />
         */
        public static function ScrollView({
            key = "", style = null, className = "", cls = "", horizontal = false, contentContainerStyle = null,
            contentContainerClassName = "", focusGroup = true, showsVerticalScrollIndicator = true,
            showsHorizontalScrollIndicator = true, onScroll = null, ref = null, entering = null, exiting = null, layout = null,
            children = null,
        }: AnimatedScrollViewProps): Tag
        {
            return Components.use("Animated.ScrollView", key, () => {
                const resolved = withRef(useInlineStyle(style), ref);
                // Its ref follows its scrolling (useScrollViewOffset)
                let scrolled = onScroll;
                if (ref != null)
                {
                    ref.horizontal = horizontal;
                    scrolled = (e: any) => { ref.scrolled(e); if (onScroll != null) { onScroll(e); } };
                }
                const config = useContext(layoutConfigs);
                const made = React.Native.ScrollView({ style: guarded(resolved, config, exiting), cls, className, horizontal,
                    contentContainerStyle, contentContainerClassName, focusGroup, showsVerticalScrollIndicator,
                    showsHorizontalScrollIndicator, onScroll: scrolled, children });
                return moving(made, config, entering, exiting, layout);
            });
        }

        /** A FlatList whose rows move as `itemLayoutAnimation` says (see AnimatedFlatList). */
        public static function FlatList({
            key = "", data, renderItem, keyExtractor = null, ItemSeparatorComponent = null, ListHeaderComponent = null,
            ListFooterComponent = null, ListEmptyComponent = null, onEndReached = null, onEndReachedThreshold = 0.5, extraData = null,
            horizontal = false, style = null, className = "", cls = "", itemHeight = 0.0f, numColumns = 1, gap = 0.0f,
            variableHeights = false, focusGroup = true, onPressItem = null, onHoverItem = null, itemLayoutAnimation = null,
            skipEnteringExitingAnimations = false,
        }: AnimatedFlatListProps): Tag
        {
            return AnimatedFlatList({ key, data, renderItem, keyExtractor, ItemSeparatorComponent, ListHeaderComponent,
                ListFooterComponent, ListEmptyComponent, onEndReached, onEndReachedThreshold, extraData, horizontal, style, className,
                cls, itemHeight, numColumns, gap, variableHeights, focusGroup, onPressItem, onHoverItem, itemLayoutAnimation,
                skipEnteringExitingAnimations });
        }
    }

    /**
     * A component made animated: here every component's style takes animated styles already, so it is the component.
     *
     * @param component The component.
     * @returns It.
     */
    public function createAnimatedComponent<T>(component: T): T { return component; }

    function withProps(style: any, animatedProps: AnimatedStyle): any
    {
        if (animatedProps == null) { return style; }
        if (style == null) { return animatedProps; }
        const both: any[] = [style, animatedProps];
        return both;
    }

    function withRef(style: any, ref: AnimatedRef): any
    {
        if (ref == null) { return style; }
        if (style == null) { return ref; }
        const both: any[] = [style, ref];
        return both;
    }

    // Its way in (unless a LayoutAnimationConfig skips it as they first come together), its way out and its moves
    function moving(made: Tag, config: LayoutConfig, entering: LayoutAnimation, exiting: LayoutAnimation, layout: LayoutTransition): Tag
    {
        const skipIn = config != null && config.skipEntering && !config.mounted;
        if (entering != null && !skipIn) { made.prop("enter", entering.spec()); }
        if (exiting != null) { made.prop("exit", exiting.spec()); }
        if (layout != null) { made.prop("layout", layout.spec()); }
        return made;
    }

    // Under a LayoutAnimationConfig that skips exits: its element known to the config, which takes its exit away as the
    // config goes
    function guarded(style: any, config: LayoutConfig, exiting: LayoutAnimation): any
    {
        if (config == null || !config.skipExiting || exiting == null) { return style; }
        const both: any[] = [style, config.guard];
        return both;
    }

    // ---- LayoutAnimationConfig ---------------------------------------------------------------------------------

    /** What a LayoutAnimationConfig says to the Animated components under it. Not for apps. */
    public class LayoutConfig
    {
        public skipEntering: bool = false;
        public skipExiting: bool = false;

        /** Whether it has come (its children rendered with it are in). */
        public mounted: bool = false;

        /** The elements under it with a way out, taken away as it goes. */
        public guard: ExitGuard = new ExitGuard();
    }

    /** The elements under a LayoutAnimationConfig that skips exits. Not for apps. */
    public class ExitGuard extends LiveStyle
    {
        private targets: List<Target> = new List<Target>();

        /**
         * @param surface The element's surface.
         * @param id The element.
         */
        public override function attach(surface: Surface, id: int) { self.targets.add(new Target(surface, id)); }

        /**
         * @param surface The element's surface.
         * @param id The element.
         * @param gone Whether it is gone.
         */
        public override function detach(surface: Surface, id: int, gone: bool)
        {
            for (let i = self.targets.count() - 1; i >= 0; i--)
            {
                const target = self.targets.get(i);
                if (target.id == id && target.surface == surface) { self.targets.removeAt(i); }
            }
        }

        /** Their ways out taken away: they go at once. */
        public function drop()
        {
            foreach (const target in self.targets) { target.surface.commits().motionChanged(target.id, "exit", "null"); }
        }
    }

    const layoutConfigs = Hooks.createContext<LayoutConfig>(null);

    /** What a LayoutAnimationConfig takes. */
    public type LayoutAnimationConfigProps = { skipEntering?: bool, skipExiting?: bool, children?: any[] };

    /**
     * Skips the layout animations of the Animated components under it: their entering animations as they come with it
     * (`skipEntering`), their exiting ones as they go with it (`skipExiting`). Those that come or go on their own animate.
     *
     * @example
     * <LayoutAnimationConfig skipEntering>{rows.map(row => <Animated.View key={row.id} entering={FadeIn} />)}</LayoutAnimationConfig>
     */
    public function LayoutAnimationConfig({ skipEntering = false, skipExiting = false, children = null }: LayoutAnimationConfigProps): Tag
    {
        return Components.use("LayoutAnimationConfig", "", () => {
            const kept = useRef<LayoutConfig>(null);
            if (kept.value == null) { kept.value = new LayoutConfig(); }
            const config = kept.value;
            config.skipEntering = skipEntering;
            config.skipExiting = skipExiting;
            useEffect(() => { config.mounted = true; }, []);
            // Going: before its children's elements are taken away, their exits are
            useLayoutEffect(() => {
                return () => { if (config.skipExiting) { config.guard.drop(); } };
            }, []);
            Hooks.provide(layoutConfigs, config);
            return Element.group(Element.kids(children));
        });
    }

    // ---- shared values right in a style ------------------------------------------------------------------------

    /**
     * Shared values right in an Animated component's opacity and transforms, bound to its element: the host reads them
     * natively every frame, with no call into the script at all. Not for apps (an Animated component makes it).
     */
    public class BoundStyle extends LiveStyle
    {
        private channels: List<int> = new List<int>();
        private values: List<SharedValue> = new List<SharedValue>();
        private targets: List<Target> = new List<Target>();

        /**
         * The channels and values of this render: bound again where they changed.
         *
         * @param channels The motion channels.
         * @param values The value each is bound to.
         */
        public function update(channels: List<int>, values: List<SharedValue>)
        {
            let same = channels.count() == self.channels.count();
            for (let i = 0; same && i < channels.count(); i++)
            {
                same = channels.get(i) == self.channels.get(i) && values.get(i) == self.values.get(i);
            }
            if (same) { return; }
            foreach (const target in self.targets) { self.bind(target, false); }
            self.channels = channels;
            self.values = values;
            foreach (const target in self.targets) { self.bind(target, true); }
        }

        private function bind(target: Target, on: bool)
        {
            const commit = target.surface.commits();
            for (let i = 0; i < self.channels.count(); i++)
            {
                commit.boundTo(target.id, self.channels.get(i), on ? self.values.get(i).id : -1);
            }
        }

        /**
         * @param surface The element's surface.
         * @param id The element.
         */
        public override function attach(surface: Surface, id: int)
        {
            const target = new Target(surface, id);
            self.targets.add(target);
            self.bind(target, true);
        }

        /**
         * @param surface The element's surface.
         * @param id The element.
         * @param gone Whether it is gone.
         */
        public override function detach(surface: Surface, id: int, gone: bool)
        {
            for (let i = self.targets.count() - 1; i >= 0; i--)
            {
                const target = self.targets.get(i);
                if (target.id != id || target.surface != surface) { continue; }
                self.targets.removeAt(i);
                if (!gone) { self.bind(target, false); }
            }
        }
    }

    // The motion channel a style key or a transform's names, or -1
    function channelOf(name: string): int { return Commit.channelOf(name); }

    // A style with shared values in it (`{ opacity: fade, transform: [{ translateX: x }] }`): the rest as it is, the
    // values in opacity and transforms bound natively, any others (a width) read by an animated style
    function useInlineStyle(given: any): any
    {
        const live = useRef<AnimatedStyle>(null);
        const bound = useRef<BoundStyle>(null);
        const motion = useRef<CSSMotion>(null);
        if (motion.value == null) { motion.value = new CSSMotion(); }
        useEffect(() => {
            return () => {
                if (live.value != null) { live.value.dispose(); }
                motion.value.dispose();
            };
        }, []);
        // Its CSS animations and transitions played by a live style of their own
        const style = motion.value.update(given);
        if (!holdsShared(style)) { return style; }

        const channels = new List<int>();
        const values = new List<SharedValue>();
        gatherBound(style, channels, values);
        const parts = new List<any>();
        parts.add(plainPart(style));
        if (channels.count() > 0)
        {
            if (bound.value == null) { bound.value = new BoundStyle(); }
            bound.value.update(channels, values);
            parts.add(bound.value);
        }
        if (holdsOther(style))
        {
            const worklet = () => { return sharedPart(style); };
            if (live.value == null) { live.value = new AnimatedStyle(worklet, false); }
            else { live.value.replace(worklet, null); }
            parts.add(live.value);
        }
        return parts.toArray();
    }

    function holdsShared(style: any): bool
    {
        if (style == null || style is LiveStyle) { return false; }
        if (style is any[] list)
        {
            foreach (const one in list) { if (holdsShared(one)) { return true; } }
            return false;
        }
        foreach (const key in Object.keys(style))
        {
            const value = style[key];
            if (value is Mutable) { return true; }
            if (key == "transform" && value is any[] transforms)
            {
                foreach (const transform in transforms)
                {
                    if (transform == null) { continue; }
                    foreach (const name in Object.keys(transform)) { if (transform[name] is Mutable) { return true; } }
                }
            }
        }
        return false;
    }

    // Shared values an animated style reads: those that are no motion channel (a width, a colour), and those of any
    // other kind than a number (a SharedValue<string> "45deg" in a rotate)
    function holdsOther(style: any): bool
    {
        if (style == null || style is LiveStyle) { return false; }
        if (style is any[] list)
        {
            foreach (const one in list) { if (holdsOther(one)) { return true; } }
            return false;
        }
        foreach (const key in Object.keys(style))
        {
            const value = style[key];
            if (key == "transform" && value is any[] transforms)
            {
                foreach (const transform in transforms)
                {
                    if (transform == null) { continue; }
                    foreach (const name in Object.keys(transform))
                    {
                        if (transform[name] is Mutable && (channelOf(name) <= 0 || !(transform[name] is SharedValue))) { return true; }
                    }
                }
                continue;
            }
            if (value is Mutable && (channelOf(key) < 0 || !(value is SharedValue))) { return true; }
        }
        return false;
    }

    // The shared values in opacity and the transforms, with their channels (a later one of a channel wins)
    function gatherBound(style: any, channels: List<int>, values: List<SharedValue>)
    {
        if (style == null || style is LiveStyle) { return; }
        if (style is any[] list)
        {
            foreach (const one in list) { gatherBound(one, channels, values); }
            return;
        }
        foreach (const key in Object.keys(style))
        {
            const value = style[key];
            if (value is SharedValue shared && channelOf(key) == Commit.opacity) { put(channels, values, Commit.opacity, shared); }
            if (key == "transform" && value is any[] transforms)
            {
                foreach (const transform in transforms)
                {
                    if (transform == null) { continue; }
                    foreach (const name in Object.keys(transform))
                    {
                        const channel = channelOf(name);
                        if (channel > 0 && transform[name] is SharedValue moved) { put(channels, values, channel, moved); }
                    }
                }
            }
        }
    }

    function put(channels: List<int>, values: List<SharedValue>, channel: int, value: SharedValue)
    {
        const at = channels.indexOf(channel);
        if (at >= 0) { values.set(at, value); return; }
        channels.add(channel);
        values.add(value);
    }

    // The entries that are shared values but no motion channel, read
    function sharedPart(style: any): any
    {
        const made: any = {};
        gatherShared(style, made);
        return made;
    }

    function gatherShared(style: any, into: any)
    {
        if (style == null || style is LiveStyle) { return; }
        if (style is any[] list)
        {
            foreach (const one in list) { gatherShared(one, into); }
            return;
        }
        foreach (const key in Object.keys(style))
        {
            const value = style[key];
            if (key == "transform" && value is any[] transforms)
            {
                const read = new List<any>();
                foreach (const transform in transforms)
                {
                    if (transform == null) { continue; }
                    foreach (const name in Object.keys(transform))
                    {
                        const one = transform[name];
                        if (one is Mutable shared && (channelOf(name) <= 0 || !(one is SharedValue)))
                        {
                            const made: any = {};
                            made[name] = shared.current();
                            read.add(made);
                        }
                    }
                }
                if (read.count() > 0) { into.transform = read.toArray(); }
                continue;
            }
            if (value is Mutable mutable && (channelOf(key) < 0 || !(value is SharedValue))) { into[key] = mutable.current(); }
        }
    }

    // The rest: the style without its shared values (a transform list keeps what is no shared value)
    function plainPart(style: any): any
    {
        if (style == null || style is LiveStyle) { return style; }
        if (style is any[] list)
        {
            const parts = new List<any>();
            foreach (const one in list) { parts.add(plainPart(one)); }
            return parts.toArray();
        }
        const made: any = {};
        foreach (const key in Object.keys(style))
        {
            const value = style[key];
            if (value is Mutable) { continue; }
            if (key == "transform" && value is any[] transforms)
            {
                const kept = new List<any>();
                foreach (const transform in transforms)
                {
                    if (transform == null) { continue; }
                    let plain = true;
                    foreach (const name in Object.keys(transform)) { if (transform[name] is Mutable) { plain = false; } }
                    if (plain) { kept.add(transform); }
                }
                if (kept.count() > 0) { made.transform = kept.toArray(); }
                continue;
            }
            made[key] = value;
        }
        return made;
    }
}
