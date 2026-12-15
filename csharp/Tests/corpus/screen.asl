// A screen, and what it takes to put one on the display.
//
// The markup is React.Html — one function per tag, each taking `key`, `id`, `cls` and
// `style` — and it produces tags. Nothing here says what anything looks like: `cls="btn primary"`
// names two styles and says nothing about either, and the stylesheet beside it says what they mean.
//
// The host turns those tags into the host's UI elements, and from there it is the CSS engine's problem:
// selectors, several classes at once, specificity, inheritance, `:hover`. That machinery already
// exists in the host's CSS engine and is the one thing nobody should write a second time.
module Example
{
    import { Tag } from React;
    import { div, span, button, ul, li, h2, text } from React.Html;
    import { List } from System.Collections;

    public static class Theme
    {
        // Real CSS, because the host's UI already parses, matches and cascades it. A second way to say the
        // same thing in any would be a second thing to keep correct, and one a designer could not
        // open.
        public static function sheet(): string
        {
            return """
                #inbox        { width: 320px; padding: 12px; background: #ffffff; }
                .row          { display: flex; gap: 8px; align-items: center; }
                .title        { font-size: 18px; color: #222222; }
                .muted        { color: #888888; }
                .count        { font-size: 14px; color: #000000; }
                .btn          { padding: 6px 10px; border: 1px solid #888888; }
                .btn.primary  { border-color: #0066cc; color: #0066cc; font-weight: 600; }
                .btn:hover    { background: #f4f4f4; }
                .row > .btn   { margin-left: 4px; }
                """;
        }
    }

    public static class Screen
    {
        // One function, taking what it needs and returning what it looks like. Called again when
        // either changes, and the host works out what actually moved.
        public static function render(user: string, unread: int, messages): Tag
        {
            const rows = new List<Tag>();
            for (let i = 0; i < messages.length; i = i + 1)
            {
                const message = messages[i];
                const from: string = message.from;

                // The key is identity across renders. Without it the host matches children by
                // position, and inserting one at the top re-labels every row below it.
                rows.add(<li key={message.id} cls="row">
                            <span cls="title">{from}</span>
                            <span cls="muted">{message.at}</span>
                         </li>);
            }

            return <div id="inbox" cls="panel">
                <div cls="row">
                    <h2 cls="title">Inbox</h2>
                    <span cls="muted">{user}</span>
                </div>

                <span cls="count">You have {unread} unread messages.</span>

                <ul cls="messages">{rows}</ul>

                <div cls="row">
                    <button label="Read" cls="btn primary"
                            onClick={(e: any) => { Example.Screen.read(); }} />
                    <button label="Later" cls="btn" />
                </div>
            </div>;
        }

        private static function read() { }
    }

    public static class Program
    {
        public static function inbox(): any
        {
            return [ { "id": "m1", "from": "Grace", "at": "09:12" },
                     { "id": "m2", "from": "Alan",  "at": "11:40" } ];
        }

        public static function run(): string
        {
            return Theme.sheet() + "\n" + Screen.render("Ada", 3, Program.inbox()).toText();
        }
    }
}
