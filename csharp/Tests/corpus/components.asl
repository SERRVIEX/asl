// Two components, each carrying its own styles.
//
// They both call something `.row`, because they were written by different people on different days
// and neither read the other. That collision is the thing to solve, and this file exists to show it
// happening before it is solved.
module Example
{
    import { div, span, button, h2 } from React.Html;

    // ---- a component, and the styles it needs ---------------------------------------------------
    public static class Toolbar
    {
        public static function sheet(): string
        {
            return """
                .row  { display: flex; gap: 4px; }
                .btn  { font-size: 12px; color: #333333; }
                """;
        }

        public static function render(): any
        {
            return <div cls="row">
                <button label="Save" cls="btn" />
                <button label="Undo" cls="btn" />
            </div>;
        }
    }

    // ---- another, written without reading the first ---------------------------------------------
    public static class Inbox
    {
        public static function sheet(): string
        {
            return """
                .row   { display: flex; gap: 16px; align-items: center; }
                .title { font-size: 20px; color: #0066cc; font-weight: 600; }
                """;
        }

        public static function render(user: string): any
        {
            return <div cls="row">
                <h2 cls="title">Inbox</h2>
                <span cls="muted">{user}</span>
            </div>;
        }
    }

    public static class Screen
    {
        public static function render(user: string): any
        {
            return <div id="app">
                {Toolbar.render()}
                {Inbox.render(user)}
            </div>;
        }
    }

    public static class Program
    {
        public static function run(): string { return "" + Screen.render("Ada"); }
    }
}
