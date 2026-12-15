// Expo's expo-web-browser: a web page in the app's own browser, over the app — iOS's Safari view, Android's Custom Tab;
// on a computer the system's browser.
//
//     const result = await openBrowserAsync("https://example.com/help");   // { type: "cancel" } once closed (iOS)
//     dismissBrowser();
module Expo.WebBrowser
{
    import { Bridge } from Expo;
    import { Promise } from System;

    /**
     * How it looks: its bars' colours ("#rrggbb"), whether its bars hide as the page scrolls (iOS), reader mode (iOS),
     * the page's title in the toolbar and the share item (Android), a sheet rather than the whole screen (iOS).
     */
    public type WebBrowserOpenOptions = {
        toolbarColor?: string,
        controlsColor?: string,
        enableBarCollapsing?: bool,
        readerMode?: bool,
        showTitle?: bool,
        enableDefaultShareMenuItem?: bool,
        presentationStyle?: string,
    };

    /**
     * How it ended: "cancel" the person closed it (iOS), "dismiss" `dismissBrowser` closed it, "opened" it opened and
     * nothing tells when it closes (Android, a computer), "locked" one is open already.
     */
    public type WebBrowserResult = { type: string };

    /**
     * Opens a web page in the app's own browser.
     *
     * @param url The page (http or https).
     * @returns How it ended (iOS: once it closes).
     * @example
     * await openBrowserAsync("https://example.com/help");
     */
    public async function openBrowserAsync(url: string): Promise<WebBrowserResult> { return await openBrowserAsync(url, {}); }

    /**
     * Opens a web page in the app's own browser, looking as asked.
     *
     * @param url The page (http or https).
     * @param options Its colours and bars.
     * @returns How it ended (iOS: once it closes).
     * @example
     * await openBrowserAsync("https://example.com/help", { toolbarColor: "#111111", controlsColor: "#ffffff" });
     */
    public async function openBrowserAsync(url: string, options: WebBrowserOpenOptions): Promise<WebBrowserResult>
    {
        const result: WebBrowserResult = await Bridge.call("webBrowser.open", { url, options });
        return result;
    }

    /** Closes the app's browser when it is open (iOS); its openBrowserAsync answers "dismiss". */
    public function dismissBrowser() { Bridge.send("webBrowser.dismiss", null); }
}
