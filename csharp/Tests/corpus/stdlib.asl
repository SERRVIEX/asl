module Example
{
    import { DateTime, TimeSpan, Guid } from System;
    import { StringBuilder, Strings, Numbers, Regex, Match } from System.Text;
    import { Path } from System.IO;
    import { Uri, Http, HttpResponse } from System.Net;
    import { SHA256, SHA1, MD5, CRC32 } from System.Security;

    // The parts of the library whose answers are FIXED, so the tests can check them. Anything reading the
    // clock or the random source is exercised elsewhere - a test whose expected output changes every
    // second tests nothing.
    public class Program
    {
        public static function run(): string
        {
            let text = "";

            // Dates, including the two cases that catch a broken calendar: a leap day, and an instant
            // before the epoch where a truncating division puts you on the wrong day.
            text = text + "epoch=" + DateTime.fromUnixMilliseconds(0).toString() + "\n";
            text = text + "moon=" + DateTime.fromParts(1969, 7, 20, 20, 17, 40).toString() + "\n";
            text = text + "leap=" + DateTime.fromParts(2024, 2, 29, 12, 0, 0).toString() + "\n";

            const leap = DateTime.fromParts(2024, 2, 29, 12, 0, 0);
            text = text + "rollover=" + leap.add(TimeSpan.fromDays(1)).toString() + "\n";
            text = text + "y2k=" + DateTime.fromParts(2000, 1, 1, 0, 0, 0).unixMilliseconds + "\n";
            text = text + "weekday=" + leap.dayOfWeek() + "\n";

            // The case a calendar gets wrong: the 31st plus a month is the last day of the next
            // month, not the 3rd of the one after.
            const jan31 = DateTime.fromParts(2024, 1, 31, 10, 30, 0);
            text = text + "addmonth=" + jan31.addMonths(1).toString() + "\n";
            text = text + "addyear=" + jan31.addYears(1).toString() + "\n";
            text = text + "daysin=" + DateTime.daysInMonth(2024, 2) + ","
                 + DateTime.daysInMonth(2023, 2) + "\n";
            text = text + "isleap=" + DateTime.isLeapYear(2024) + "," + DateTime.isLeapYear(1900)
                 + "," + DateTime.isLeapYear(2000) + "\n";
            text = text + "doy=" + jan31.dayOfYear() + "\n";
            text = text + "names=" + jan31.dayName() + "," + jan31.monthName() + "\n";
            text = text + "format=" + jan31.format("dddd dd MMMM yyyy HH:mm:ss") + "\n";
            text = text + "eom=" + jan31.endOfMonth().toString() + "\n";

            let ok = false;
            const parsed = DateTime.parse("2026-08-28T09:30:15Z", out ok);
            text = text + "parsed=" + parsed.toString() + "," + ok + "\n";

            // A hash, against the published vectors.
            text = text + "sha-empty=" + SHA256.ofText("") + "\n";
            text = text + "sha-abc=" + SHA256.ofText("abc") + "\n";
            text = text + "sha-long=" + SHA256.ofText(Strings.repeat("a", 1000)) + "\n";

            // The three that are here to read old formats, not to protect anything.
            text = text + "sha1=" + SHA1.ofText("abc") + "\n";
            text = text + "md5=" + MD5.ofText("abc") + "\n";
            text = text + "crc=" + CRC32.hexOfText("123456789") + "\n";

            // Text.
            const built = new StringBuilder();
            for (let i = 0; i < 2000; i = i + 1) { built.append("" + (i % 10)); }
            text = text + "built=" + built.length() + "," + built.toString().substring(0, 12) + "\n";
            text = text + "pad=" + Strings.padLeft("7", 5, "0") + "," + Strings.padRight("x", 4, ".") + "\n";
            text = text + "split=" + Strings.splitInto(",", "a,b,,c").count() + "\n";

            const parsedInt = Numbers.parseInt("-1234", out ok);
            text = text + "int=" + parsedInt + "," + ok + "\n";
            Numbers.parseInt("12x", out ok);
            text = text + "bad=" + ok + "\n";

            // Paths, which are string work and so have fixed answers.
            text = text + "path=" + Path.join("a/b", "c.txt") + "," + Path.extension("/x/c.tar.gz")
                 + "," + Path.fileName("/x/c.tar.gz") + "," + Path.normalise("a/./b/../c") + "\n";
            text = text + "dotfile=[" + Path.extension(".gitignore") + "]\n";

            // Regular expressions.
            const email = Regex.compile("(\\w+)@(\\w+)\\.(\\w+)");
            const found = email.find("write to bob@example.com now", 0);
            text = text + "regex=" + found.value("write to bob@example.com now")
                 + "," + found.groups.get(1) + "," + found.groups.get(3) + "\n";
            const digits = Regex.compile("\\d+");
            text = text + "findall=" + digits.findAll("a1 bb22 ccc333").count() + "\n";
            text = text + "replace=" + digits.replace("a1 bb22 ccc333", "#") + "\n";
            text = text + "lazy=" + Regex.compile("<.+?>").find("<a><b>", 0).value("<a><b>") + "\n";

            // A URL taken apart, and a response parsed - both string work, both with fixed answers.
            let urlOk = false;
            const url = Uri.parse("https://api.example.com:8443/v1/users?id=42&name=bob%20smith#top",
                                out urlOk);
            text = text + "uri=" + url.scheme + "," + url.host + "," + url.port + "," + url.pathPart
                 + "," + url.fragment + "\n";
            text = text + "query=" + url.queryValues().get("name") + "\n";
            text = text + "encode=" + Uri.encode("a b&c=d") + "\n";

            const response = Http.parseResponse(
                "HTTP/1.1 404 Not Found\r\nContent-Type: text/html\r\n\r\nhello");
            text = text + "http=" + response.status + "," + response.statusText + ","
                 + response.headers.get("content-type") + "," + response.body + "\n";

            // A Guid's SHAPE is fixed even though its bits are not.
            const v4 = Guid.newV4();
            const v7 = Guid.newV7();
            text = text + "guid=" + v4.version() + v7.version() + "," + v4.toString().length
                 + "," + (v7.timeMilliseconds() > 1700000000000) + "," + v4.timeMilliseconds();
            return text;
        }
    }
}
