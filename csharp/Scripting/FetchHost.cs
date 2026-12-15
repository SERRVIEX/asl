#nullable enable
using System;
using System.Collections.Concurrent;
using System.Collections.Generic;
using System.Linq;
using System.Net;
using System.Net.Http;
using System.Text;
using System.Threading;
using System.Threading.Tasks;

namespace ASL;

using ASL.Runtime;

/// <summary>The engine's half of <c>fetch</c> (<c>System.FetchNative</c> in the library).</summary>
/// <remarks>
/// <para>
/// A request is sent here, by the engine, and the script is not part of it: <c>start</c> hands back an
/// id at once, the request runs on the host's own I/O, and the answer waits here until the script's event
/// loop asks for it (<c>EventLoop.watch</c>) and settles the fetch's promise. A script never runs
/// anywhere but its own thread and never waits.
/// </para>
/// <para>
/// Only to approved domains (<see cref="ASLDomains"/>): the address asked for, and every address a
/// redirect leads to, which is why redirects are followed here rather than by the client.
/// </para>
/// </remarks>
internal static class FetchHost
{
    private const int MostRedirects = 20;

    private static readonly TimeSpan DefaultTimeout = TimeSpan.FromSeconds(100);
    private static readonly ConcurrentDictionary<long, Request> Requests = new();
    private static readonly Lazy<HttpClient> Client = new(() => new HttpClient(new SocketsHttpHandler
    {
        AllowAutoRedirect = false,
        AutomaticDecompression = DecompressionMethods.All,
    })
    {
        Timeout = Timeout.InfiniteTimeSpan,
    });

    private static long _next;

    /// <summary>Binds the library's <c>FetchNative</c> for one script.</summary>
    /// <param name="host">The script's host functions.</param>
    /// <param name="domains">Its own list, or null for <see cref="ASLRuntime.ApprovedDomains"/>.</param>
    public static void Bind(HostFunctions host, ASLDomains? domains)
    {
        // Why the last start was refused: the script asks straight after
        string refusal = string.Empty;

        host.Bind("System.FetchNative.start", (context, a) =>
        {
            ASLDomains approved = domains ?? ASLRuntime.ApprovedDomains;
            string url = Text(a, 1) ?? string.Empty;
            if (!Uri.TryCreate(url, UriKind.Absolute, out Uri? address))
            {
                refusal = $"'{url}' is not an address";
                return Value.Int(-1);
            }

            if (!approved.Allows(address))
            {
                refusal = Refusal(address);
                return Value.Int(-1);
            }

            return Value.Int(Start(approved, Text(a, 0) ?? "GET", address, url, Text(a, 2) ?? string.Empty, Text(a, 3),
                HostFunctions.Argument(a, 4).Bits != 0, HostFunctions.Argument(a, 5).Bits));
        });
        host.Bind("System.FetchNative.refusal", (context, a) => ScriptContext.Text(refusal));
        host.Bind("System.FetchNative.state", (context, a) => Value.Int(Find(a)?.State ?? 2));
        host.Bind("System.FetchNative.status", (context, a) => Value.Int(Find(a)?.Status ?? 0));
        host.Bind("System.FetchNative.statusText", (context, a) => ScriptContext.Text(Find(a)?.StatusText ?? string.Empty));
        host.Bind("System.FetchNative.url", (context, a) => ScriptContext.Text(Find(a)?.Url ?? string.Empty));
        host.Bind("System.FetchNative.headers", (context, a) => ScriptContext.Text(Find(a)?.Headers ?? string.Empty));
        host.Bind("System.FetchNative.body", (context, a) => ScriptContext.Text(Find(a)?.Body ?? string.Empty));
        host.Bind("System.FetchNative.error", (context, a) => ScriptContext.Text(Find(a)?.Error ?? "no such request"));
        host.Bind("System.FetchNative.release", (context, a) =>
        {
            Requests.TryRemove(HostFunctions.Argument(a, 0).Bits, out _);
            return default;
        });
    }

    private static string Refusal(Uri address)
        => address.Scheme is not ("http" or "https")
            ? $"'{address.Scheme}:' is not fetched: only http and https"
            : $"'{address.IdnHost}' is not an approved domain (ASLRuntime.ApprovedDomains or ASLOptions.ApprovedDomains)";

    private static string? Text(Value[] arguments, int index) => (HostFunctions.Argument(arguments, index).Object as ScriptString)?.Text;

    private static Request? Find(Value[] arguments) => Requests.GetValueOrDefault(HostFunctions.Argument(arguments, 0).Bits);

    private static long Start(ASLDomains approved, string method, Uri address, string url, string headers, string? body, bool follow, long milliseconds)
    {
        long id = Interlocked.Increment(ref _next);
        var request = new Request();
        Requests[id] = request;
        TimeSpan timeout = milliseconds > 0 ? TimeSpan.FromMilliseconds(milliseconds) : DefaultTimeout;
        _ = Send(request, approved, method, address, url, headers, body, follow, timeout);
        return id;
    }

    private static async Task Send(
        Request request, ASLDomains approved, string method, Uri address, string url, string headers, string? body, bool follow, TimeSpan timeout)
    {
        try
        {
            using var cancel = new CancellationTokenSource(timeout);
            Uri at = address;
            for (int hop = 0; ; hop++)
            {
                using HttpRequestMessage message = Message(method, at, headers, body);
                using HttpResponseMessage response = await Client.Value.SendAsync(message, HttpCompletionOption.ResponseContentRead, cancel.Token).ConfigureAwait(false);

                // A redirect is a new request: to an approved domain, or not at all
                if (follow && IsRedirect(response.StatusCode) && response.Headers.Location is { } location)
                {
                    if (hop >= MostRedirects)
                    {
                        Fail(request, $"more than {MostRedirects} redirects");
                        return;
                    }

                    Uri next = location.IsAbsoluteUri ? location : new Uri(at, location);
                    if (!approved.Allows(next))
                    {
                        Fail(request, "redirected to " + Refusal(next));
                        return;
                    }

                    // 303, and 301/302 after a POST, go on as a GET with no body, as browsers do
                    if (response.StatusCode == HttpStatusCode.SeeOther
                        || (response.StatusCode is HttpStatusCode.MovedPermanently or HttpStatusCode.Found && method == "POST"))
                    {
                        method = method == "HEAD" ? "HEAD" : "GET";
                        body = null;
                    }

                    at = next;
                    continue;
                }

                request.Status = (int)response.StatusCode;
                request.StatusText = response.ReasonPhrase ?? string.Empty;
                request.Url = at == address ? url : at.ToString();

                var lines = new StringBuilder();
                foreach (KeyValuePair<string, IEnumerable<string>> header in response.Headers.Concat(response.Content.Headers))
                {
                    lines.Append(header.Key).Append(": ").Append(string.Join(", ", header.Value)).Append('\n');
                }

                request.Headers = lines.ToString();
                request.Body = await response.Content.ReadAsStringAsync(cancel.Token).ConfigureAwait(false);
                request.State = 1;
                return;
            }
        }
        catch (OperationCanceledException)
        {
            Fail(request, $"no answer within {timeout.TotalSeconds:0.###} s");
        }
        catch (Exception failure) when (failure is HttpRequestException or InvalidOperationException or UriFormatException or ArgumentException or FormatException)
        {
            Fail(request, failure.Message);
        }
    }

    private static bool IsRedirect(HttpStatusCode status) => status is HttpStatusCode.MovedPermanently or HttpStatusCode.Found
        or HttpStatusCode.SeeOther or HttpStatusCode.TemporaryRedirect or HttpStatusCode.PermanentRedirect;

    private static void Fail(Request request, string error)
    {
        request.Error = error;
        request.State = 2;
    }

    // The request as the script described it: `Name: value` lines, a body as UTF-8 text
    private static HttpRequestMessage Message(string method, Uri address, string headers, string? body)
    {
        var message = new HttpRequestMessage(new HttpMethod(method), address);
        if (body is not null)
        {
            message.Content = new StringContent(body, Encoding.UTF8);
            message.Content.Headers.ContentType = null;
        }

        bool typed = false;
        foreach (string line in headers.Split('\n'))
        {
            int colon = line.IndexOf(':', StringComparison.Ordinal);
            if (colon <= 0)
            {
                continue;
            }

            string name = line[..colon].Trim();
            string value = line[(colon + 1)..].Trim();

            // A header about the body goes with the body; every other with the request
            if (!message.Headers.TryAddWithoutValidation(name, value) && message.Content is not null)
            {
                message.Content.Headers.TryAddWithoutValidation(name, value);
                typed |= string.Equals(name, "Content-Type", StringComparison.OrdinalIgnoreCase);
            }
        }

        if (message.Content is not null && !typed)
        {
            message.Content.Headers.TryAddWithoutValidation("Content-Type", "text/plain;charset=UTF-8");
        }

        return message;
    }

    private sealed class Request
    {
        // 0 going, 1 answered, 2 failed: written last, so what it says is there when it says so
        private volatile int _state;

        public int State { get => _state; set => _state = value; }

        public int Status { get; set; }

        public string StatusText { get; set; } = string.Empty;

        public string Url { get; set; } = string.Empty;

        public string Headers { get; set; } = string.Empty;

        public string Body { get; set; } = string.Empty;

        public string Error { get; set; } = string.Empty;
    }
}
