module Example
{
    import { Tag, Components } from React;
    import { col, row, button, h2 } from React.Html;

    // A user interface, written as elements.
    //
    // A component is an ordinary method that returns a `Tag`, and `<Panel width=200>` is that method
    // being called - the attributes are its named arguments and the children are one more. The tags
    // it is made of (`col`, `row`, `button`) are the host's: what a tree of them looks like on screen
    // is somebody else's job.
    //
    // What that buys: a typo in a tag is a compile error rather than a string nothing renders; a
    // component takes typed parameters, so `width="wide"` is caught; and composition is just calling.
    public class Ui
    {
        // `width` is positional - required, so no panel can exist without one. Everything in the
        // `{ }` group is optional, which is what makes it read like markup. `{children}` puts what was
        // between the panel's brackets where it goes.
        public static function Panel(width: int, { title = "", children = null }: { title?: string, children?: any[] }): Tag
        {
            return <col cls="panel" style={{ width: width }}>
                <h2>{title}</h2>
                {children}
            </col>;
        }

        public static function Words({ size = 14, colour = "#000", children = null }: { size?: int, colour?: string, children?: any[] }): Tag
        {
            return <row style={{ fontSize: size, color: colour }}>{children}</row>;
        }

        // Two labelled groups, both with a `width`. An attribute says which one it means.
        public static function Action(label: string, border: { width = 1, colour = "#888" }: { width?: int, colour?: string },
                                 shadow: { width = 0 }: { width?: int }): Tag
        {
            return <button label={label} style={{ borderWidth: border.width, borderColor: border.colour,
                                                  shadowWidth: shadow.width }} />;
        }
    }

    public class Program
    {
        public static function screen(user: string, unread: int): Tag
        {
            return <Ui.Panel width=320 title="Inbox">
                <Ui.Words size=18 colour="#222">Hello {user}</Ui.Words>
                <Ui.Words>
                    You have {unread} unread messages.
                    {/* the layout of these three lines is not part of the text */}
                </Ui.Words>
                <row>
                    <Ui.Action label="Read" border.width={2} border.colour="#06c" shadow.width={1} />
                    <Ui.Action label="Later" />
                </row>
            </Ui.Panel>;
        }

        // Its components rendered (Components.expand), then printed
        public static function run(): string { return "" + Components.expand(Program.screen("Ada", 3)).toText(); }
    }
}
