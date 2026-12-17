using System;
using System.IO;
using System.Text;

// The parent always supplies pipes. A Windows-subsystem helper does not need
// a console host or console code pages, even for non-ASCII titles and paths.
internal static class PipeConsole
{
    internal static void Connect()
    {
        var utf8 = new UTF8Encoding(false);
        Console.SetIn(new StreamReader(Console.OpenStandardInput(), utf8));
        Console.SetOut(new StreamWriter(Console.OpenStandardOutput(), utf8) { AutoFlush = true });
    }
}
