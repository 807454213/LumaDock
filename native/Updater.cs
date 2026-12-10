using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.IO;
using System.IO.Compression;
using System.Threading;
using System.Windows.Forms;

class Updater {
    static readonly string work = AppDomain.CurrentDomain.BaseDirectory;
    static readonly string stage = Path.Combine(work, "new");
    static readonly string backup = Path.Combine(work, "previous");
    static readonly string root = Directory.GetParent(work.TrimEnd(Path.DirectorySeparatorChar)).FullName;
    static readonly string target = Path.Combine(root, "LumaDock.exe");
    static readonly List<Action> undo = new List<Action>();

    static void Extract() {
        long total = 0;
        Directory.CreateDirectory(stage);
        using (var zip = ZipFile.OpenRead(Path.Combine(work, "release.zip"))) {
            if (zip.Entries.Count > 5000) throw new InvalidDataException();
            foreach (var entry in zip.Entries) {
                var name = entry.FullName.Replace('/', Path.DirectorySeparatorChar);
                if (name.Contains(":") || name.StartsWith("\\") || name.Contains("..") ||
                    Path.IsPathRooted(name) || entry.Length > 1073741824 - total)
                    throw new InvalidDataException(name);
                total += entry.Length;
                var output = Path.GetFullPath(Path.Combine(stage, name));
                if (!output.StartsWith(stage + "\\", StringComparison.OrdinalIgnoreCase))
                    throw new InvalidDataException(name);
                if (name.EndsWith("\\")) continue;
                Directory.CreateDirectory(Path.GetDirectoryName(output));
                entry.ExtractToFile(output);
            }
        }
    }

    static void Move(string from, string to) {
        for (int i = 0; ; i++) {
            try {
                if (Directory.Exists(from)) Directory.Move(from, to);
                else File.Move(from, to);
                return;
            } catch (IOException) { if (i >= 30) throw; }
              catch (UnauthorizedAccessException) { if (i >= 30) throw; }
            Thread.Sleep(200);
        }
    }

    static void Switch(string name) {
        var old = Path.Combine(root, name);
        var saved = Path.Combine(backup, name);
        var fresh = Path.Combine(stage, name);
        if (File.Exists(old) || Directory.Exists(old)) {
            Move(old, saved);
            undo.Add(delegate { Move(saved, old); });
        }
        Move(fresh, old);
        undo.Add(delegate { Move(old, fresh); });
    }

    static Process Launch(string args) {
        return Process.Start(new ProcessStartInfo(target, args) { WorkingDirectory = root, UseShellExecute = false });
    }

    static void Install(int pid) {
        var id = new DirectoryInfo(work).Name;
        if (!System.Text.RegularExpressions.Regex.IsMatch(id, @"^\.luma-update-[a-zA-Z0-9]{6}$"))
            throw new InvalidDataException();
        using (var parent = Process.GetProcessById(pid)) {
            File.WriteAllText(Path.Combine(work, "waiting"), "ready");
            if (!parent.WaitForExit(30000) || !File.Exists(Path.Combine(work, "commit"))) return;
        }
        try {
            Directory.CreateDirectory(backup);
            Directory.CreateDirectory(Path.Combine(backup, "resources"));
            foreach (var file in Directory.GetFiles(stage)) Switch(Path.GetFileName(file));
            Switch("locales");
            Switch(@"resources\app");
            using (var next = Launch("--luma-update=" + id)) {
                for (int i = 0; i < 240; i++) {
                    if (next.WaitForExit(250)) break;
                    if (File.Exists(Path.Combine(work, "started"))) return;
                }
                if (!next.HasExited) { next.Kill(); next.WaitForExit(5000); }
                throw new Exception("New version failed to start");
            }
        } catch (Exception error) {
            try { File.WriteAllText(Path.Combine(work, "failure.log"), error.ToString()); } catch (IOException) {}
            undo.Reverse();
            foreach (var action in undo) action();
            Launch("--luma-rollback");
        }
    }

    static int Main(string[] args) {
        try {
            if (args.Length == 1 && args[0] == "extract") Extract();
            else if (args.Length == 2 && args[0] == "install") Install(int.Parse(args[1]));
            else return 1;
            return 0;
        } catch (Exception e) {
            if (args.Length == 2) MessageBox.Show(e.Message + Environment.NewLine + work, "Luma Dock");
            else Console.Error.WriteLine(e);
            return 1;
        }
    }
}
