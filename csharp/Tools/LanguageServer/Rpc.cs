using System.Text;
using System.Text.Json.Nodes;

namespace ASL.LanguageServer;

/// <summary>JSON-RPC over stdin and stdout, as LSP frames it: a Content-Length header, a blank line, the JSON.</summary>
internal sealed class Rpc
{
    private readonly Stream _in = Console.OpenStandardInput();
    private readonly Stream _out = Console.OpenStandardOutput();
    private readonly object _writing = new();

    /// <summary>The next message, null when the editor closed the stream.</summary>
    public JsonObject? Read()
    {
        int length = -1;
        while (true)
        {
            string? line = ReadLine();
            if (line == null) return null;
            if (line.Length == 0) break;
            if (line.StartsWith("Content-Length:", StringComparison.OrdinalIgnoreCase)) length = int.Parse(line["Content-Length:".Length..].Trim());
        }
        if (length < 0) return null;
        byte[] body = new byte[length];
        int read = 0;
        while (read < length)
        {
            int got = _in.Read(body, read, length - read);
            if (got <= 0) return null;
            read += got;
        }
        return JsonNode.Parse(body) as JsonObject;
    }

    public void Send(JsonObject message)
    {
        message["jsonrpc"] = "2.0";
        byte[] body = Encoding.UTF8.GetBytes(message.ToJsonString());
        byte[] header = Encoding.ASCII.GetBytes($"Content-Length: {body.Length}\r\n\r\n");
        lock (_writing)
        {
            _out.Write(header);
            _out.Write(body);
            _out.Flush();
        }
    }

    public void Respond(JsonNode? id, JsonNode? result) => Send(new JsonObject { ["id"] = id?.DeepClone(), ["result"] = result });

    public void Fail(JsonNode? id, int code, string message)
        => Send(new JsonObject { ["id"] = id?.DeepClone(), ["error"] = new JsonObject { ["code"] = code, ["message"] = message } });

    public void Notify(string method, JsonNode? parameters) => Send(new JsonObject { ["method"] = method, ["params"] = parameters });

    /// <summary>A line in the editor's output panel.</summary>
    public void Log(string text) => Notify("window/logMessage", new JsonObject { ["type"] = 4, ["message"] = text });

    // A header line, without its \r\n
    private string? ReadLine()
    {
        var bytes = new List<byte>();
        while (true)
        {
            int b = _in.ReadByte();
            if (b < 0) return bytes.Count == 0 ? null : Encoding.ASCII.GetString(bytes.ToArray());
            if (b == '\n') break;
            if (b != '\r') bytes.Add((byte)b);
        }
        return Encoding.ASCII.GetString(bytes.ToArray());
    }
}
