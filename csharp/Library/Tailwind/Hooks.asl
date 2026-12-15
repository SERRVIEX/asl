// Tailwind in a component: `useTailwind()` renders it again when what its classes' variants ask changes — the window
// crossing a screen (`md:`), turning (`landscape:`), the colour scheme (`dark:`) — and gives `tw`.
//
//     function Panel(): Tag
//     {
//         const tw = useTailwind();
//         return <View className="p-4 md:p-8 dark:bg-zinc-900"><Text style={tw("text-lg")}>Hi</Text></View>;
//     }
//
// A component whose classes have none of those variants needs no hook: its classes are resolved as it renders.
module Tailwind.Hooks
{
    import { useStore } from React.Hooks;
    import { SafeArea } from React.SafeArea;
    import { Device } from React.Native;
    import { tw, Tailwind } from Tailwind;

    /** What `useTailwind` gives: Tailwind classes to a style. */
    public type Tw = (classes: string) => any;

    /**
     * Tailwind in a component: it renders again when the window crosses a screen or turns, or the colour scheme
     * changes, so its `md:`, `landscape:` and `dark:` classes follow.
     *
     * @returns `tw`: classes to a style.
     * @example
     * const tw = useTailwind();
     * <View className="flex-col md:flex-row" style={tw("gap-4")} />
     */
    public function useTailwind(): Tw
    {
        useStore(SafeArea.window, w => Tailwind.screenKey(w.width, w.height));
        useStore(Device.facts, f => f.colorScheme);
        return tw;
    }
}
