module React
{
    import { List, Map } from System.Collections;

    /** A <Suspense> being rendered: the promises its children wait for. */
    public class SuspenseFrame
    {
        /** The promises waited for. */
        public promises: List<any> = new List<any>();
    }

    /** Matching each render's tags against the fibers that persist. Not for apps. */
    public static class Reconciler
    {
        /**
         * Renders a tag where a fiber was.
         *
         * @param owner The surface.
         * @param parent The fiber above.
         * @param old The fiber there last time, or null.
         * @param tag The tag.
         * @returns The fiber now there.
         */
        public static function render(owner: Surface, parent: Fiber, old: Fiber, tag: Tag): Fiber
        {
            const key = tag.key;
            let fiber = old;
            let fresh = false;
            if (fiber == null || fiber.type != tag.type || fiber.key != key)
            {
                // A different thing in the same place: everything below it goes, its state too
                if (fiber != null) { fiber.unmount(owner.commits(), true); }
                fiber = new Fiber(tag.type, key, parent, owner);
                fiber.draws = tag.make == null && tag.type != Element.fragment && tag.type != Element.suspense;
                fresh = true;
                if (fiber.draws) { owner.made(fiber); }
            }

            // The same tag as last time: nothing to do, or only to walk down to what changed below
            if (!fresh && !fiber.dirty && fiber.element == tag)
            {
                if (fiber.childDirty)
                {
                    fiber.childDirty = false;
                    foreach (const child in fiber.children)
                    {
                        if (child.dirty || child.childDirty) { Reconciler.render(owner, fiber, child, child.element); }
                    }
                }
                return fiber;
            }

            // A memo component with the same props as last time (and nothing of its own changed): not rendered, as
            // React bails out of it; what changed below it is still walked down to
            if (!fresh && !fiber.dirty && tag.make != null && Components.unchanged(fiber.element, tag) && fiber.contextsUnchanged())
            {
                fiber.element = tag;
                if (fiber.childDirty)
                {
                    fiber.childDirty = false;
                    foreach (const child in fiber.children)
                    {
                        if (child.dirty || child.childDirty) { Reconciler.render(owner, fiber, child, child.element); }
                    }
                }
                return fiber;
            }

            fiber.childDirty = false;
            if (tag.make != null)
            {
                const mark = Hooks.mark();
                Hooks.begin(fiber);
                let produced: Tag = null;
                try
                {
                    produced = Components.render(tag);
                }
                catch (SuspendException waiting)
                {
                    // It waits for a promise: nothing from it this time (its effects dropped), and its boundary told
                    Hooks.end();
                    Hooks.cut(mark);
                    Reconciler.suspend(waiting.promise);
                    produced = null;
                }
                Hooks.end();
                const own = Hooks.cut(mark);

                fiber.element = tag;
                fiber.dirty = false;

                // What it made in the same place as last time: rendered there, nothing to match
                let placed = false;
                if (produced != null && fiber.children.count() == 1)
                {
                    const only = fiber.children.get(0);
                    if (only.type == produced.type && only.key == produced.key)
                    {
                        Reconciler.render(owner, fiber, only, produced);
                        placed = true;
                    }
                }

                if (!placed)
                {
                    const one = new List<Tag>();
                    if (produced != null) { one.add(produced); }
                    Reconciler.renderChildren(owner, fiber, one);
                }

                // Its own effects after its children's
                Hooks.append(own);
                return fiber;
            }

            if (tag.type == Element.suspense)
            {
                fiber.element = tag;
                fiber.dirty = false;
                Reconciler.renderBoundary(owner, fiber, tag);
                return fiber;
            }

            if (fiber.draws) { owner.commits().props(fiber.id, fresh ? null : fiber.element, tag); }
            fiber.element = tag;
            fiber.dirty = false;
            if (tag.children != null || fiber.children.count() > 0) { Reconciler.renderChildren(owner, fiber, tag.children); }
            return fiber;
        }

        // Keyed children matched by key wherever they moved to; the others by place. It
        // first walks the children that are where they were (the usual case: nothing added, removed or
        // moved), and only past the first that is not does it look keys up.
        private static function renderChildren(owner: Surface, parent: Fiber, children: List<Tag>)
        {
            const was = parent.children;
            const count = children == null ? 0 : children.count();
            const had = was.count();
            if (count == 0 && had == 0) { return; }

            // The first time: all of them new, nothing to match
            if (had == 0)
            {
                const made = new List<Fiber>(count);
                for (let i = 0; i < count; i++)
                {
                    const child = children.get(i);
                    if (child != null) { made.add(Reconciler.render(owner, parent, null, child)); }
                }
                parent.children = made;
                owner.moved(parent);
                return;
            }

            let start = 0;
            while (start < count && start < had)
            {
                const child = children.get(start);
                const fiber = was.get(start);
                if (child == null || fiber.type != child.type || fiber.key != child.key) { break; }
                start++;
            }

            // Every child where it was: rendered in place, the list kept
            if (start == count && count == had)
            {
                for (let i = 0; i < count; i++) { Reconciler.render(owner, parent, was.get(i), children.get(i)); }
                return;
            }

            let keyed: Map<string, int> = null;
            for (let i = start; i < had; i++)
            {
                const old = was.get(i);
                if (old.key.length > 0)
                {
                    if (keyed == null) { keyed = new Map<string, int>(); }
                    keyed[old.key] = i;
                }
            }

            const reused = new bool[had];
            const now = new List<Fiber>();
            let moved = count != had;
            for (let i = 0; i < count; i++)
            {
                const child = children.get(i);
                if (child == null) { continue; }
                let match: Fiber = null;
                let from = -1;
                if (i < start)
                {
                    from = i;
                }
                else if (child.key.length > 0)
                {
                    if (keyed != null && keyed.has(child.key)) { from = keyed[child.key]; keyed.removeKey(child.key); }
                }
                else if (i < was.count() && !reused[i] && was.get(i).key.length == 0)
                {
                    from = i;
                }

                if (from >= 0) { match = was.get(from); reused[from] = true; }
                const made = Reconciler.render(owner, parent, match, child);
                if (made != match || from != now.count()) { moved = true; }
                now.add(made);
            }

            for (let i = 0; i < was.count(); i++)
            {
                if (!reused[i]) { was.get(i).unmount(owner.commits(), true); moved = true; }
            }

            parent.children = now;
            if (moved) { owner.moved(parent); }
        }

        // The <Suspense> boundaries being rendered, innermost last: how many components below each suspended
        private static boundaries: List<SuspenseFrame> = new List<SuspenseFrame>();

        private static function suspend(promise: any)
        {
            if (Reconciler.boundaries.count() == 0)
            {
                throw new InvalidOperationException("A component suspended while rendering, but no <Suspense> boundary was found to show a fallback");
            }
            Reconciler.boundaries.get(Reconciler.boundaries.count() - 1).promises.add(promise);
        }

        // Its children; or, when one of them suspended, that render dropped and the fallback shown in its place until
        // the promises it waited for settle
        private static function renderBoundary(owner: Surface, fiber: Fiber, tag: Tag)
        {
            const mark = Hooks.mark();
            const frame = new SuspenseFrame();
            Reconciler.boundaries.add(frame);
            try
            {
                Reconciler.renderChildren(owner, fiber, tag.children);
            }
            finally
            {
                Reconciler.boundaries.removeAt(Reconciler.boundaries.count() - 1);
            }
            if (frame.promises.count() == 0) { return; }

            Hooks.cut(mark);
            const shown = new List<Tag>();
            const fallback: any = tag.get("fallback");
            if (fallback is Tag given)
            {
                const wrapped = new Tag(Element.fragment, "suspense-fallback");
                wrapped.children = new List<Tag>();
                wrapped.children.add(given);
                shown.add(wrapped);
            }
            Reconciler.renderChildren(owner, fiber, shown);
            foreach (const promise in frame.promises)
            {
                const waiting: any = promise;
                waiting.subscribe((value: any) => { fiber.invalidate(); }, (failed: Exception) => { fiber.invalidate(); });
            }
        }

        /**
         * The effects the pass queued, run now that the tree is settled, as React commits them: insertion
         * effects, then layout effects, then passive ones; in each phase every cleanup before any body.
         */
        public static function flush()
        {
            Reconciler.runPhase(Hooks.drain(Hooks.insertionPhase));
            Reconciler.runPhase(Hooks.drain(Hooks.layoutPhase));
            Reconciler.runPhase(Hooks.drain(Hooks.passivePhase));
        }

        private static function runPhase(due: List<EffectSlot>)
        {
            foreach (const cell in due) { cell.release(); }
            foreach (const cell in due) { cell.create(); }
        }
    }
}
