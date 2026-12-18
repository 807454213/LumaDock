using System;
using System.Collections.Generic;
using System.Globalization;
using System.Runtime.InteropServices;
using System.Text;
using System.Web.Script.Serialization;
using System.Windows.Forms;
using System.Drawing;
using System.Threading;

// Commands run on the reader thread. Out-of-context WinEvents use the UI thread.
internal static class WindowHost
{
    delegate bool EnumCallback(IntPtr w, IntPtr context);
    [DllImport("user32.dll")] static extern bool EnumWindows(EnumCallback callback, IntPtr context);
    [DllImport("user32.dll")] static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] static extern IntPtr GetShellWindow();
    [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr w);
    [DllImport("user32.dll")] static extern bool IsIconic(IntPtr w);
    [DllImport("user32.dll")] static extern bool IsZoomed(IntPtr w);
    [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr w, out Rect bounds);
    [StructLayout(LayoutKind.Sequential)]
    struct Rect { public int Left, Top, Right, Bottom; }
    [DllImport("user32.dll")] static extern IntPtr GetWindow(IntPtr w, uint command);
    [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern int GetWindowLong(IntPtr w, int index);
    [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern int GetClassName(IntPtr w, StringBuilder text, int size);
    [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern int GetWindowText(IntPtr w, StringBuilder text, int size);
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr w, out uint pid);
    [DllImport("dwmapi.dll")] static extern int DwmGetWindowAttribute(IntPtr w, int attribute, out int value, int size);
    [DllImport("kernel32.dll")] static extern IntPtr OpenProcess(uint access, bool inherit, uint pid);
    [DllImport("kernel32.dll", CharSet=CharSet.Unicode)] static extern bool QueryFullProcessImageName(IntPtr process, uint flags, StringBuilder path, ref int length);
    [DllImport("kernel32.dll")] static extern bool CloseHandle(IntPtr handle);
    [DllImport("user32.dll")] static extern bool ShowWindowAsync(IntPtr w, int mode);
    [DllImport("user32.dll")] static extern bool SetForegroundWindow(IntPtr w);
    [DllImport("user32.dll")] static extern bool ClientToScreen(IntPtr w, ref Point position);
    [DllImport("user32.dll")] static extern IntPtr SetThreadDpiAwarenessContext(IntPtr value);
    [DllImport("dwmapi.dll")] static extern int DwmRegisterThumbnail(IntPtr destination, IntPtr source, out IntPtr handle);
    [DllImport("dwmapi.dll")] static extern int DwmUnregisterThumbnail(IntPtr handle);
    [DllImport("dwmapi.dll")] static extern int DwmQueryThumbnailSourceSize(IntPtr handle, out Size size);
    [DllImport("dwmapi.dll")] static extern int DwmUpdateThumbnailProperties(IntPtr handle, ref ThumbnailProperties properties);
    [StructLayout(LayoutKind.Sequential)]
    struct ThumbnailProperties {
        public uint Flags;
        public int Left, Top, Right, Bottom, SrcLeft, SrcTop, SrcRight, SrcBottom;
        public byte Opacity;
        public int Visible, ClientOnly;
    }

    const int ExToolWindow = 0x80, ExAppWindow = 0x40000, ExNoActivate = 0x08000000;
    const int GwlExStyle = -20, DwmCloaked = 14, Restore = 9, Minimize = 6;
    const uint Owner = 4, QueryLimited = 0x1000;
    static readonly HashSet<string> ShellClasses = new HashSet<string>(StringComparer.OrdinalIgnoreCase) {
        "Shell_TrayWnd", "Shell_SecondaryTrayWnd", "WorkerW", "Progman", "Windows.UI.Core.CoreWindow",
        "TaskListThumbnailWnd", "MultitaskingViewFrame", "NotifyIconOverflowWindow"
    };

    static string Title(IntPtr w)
    {
        if (w == IntPtr.Zero || !IsWindowVisible(w) || w == GetShellWindow()) return null;
        int style = GetWindowLong(w, GwlExStyle);
        if ((style & (ExToolWindow | ExNoActivate)) != 0) return null;
        if ((style & ExAppWindow) == 0 && GetWindow(w, Owner) != IntPtr.Zero) return null;
        int cloaked;
        if (DwmGetWindowAttribute(w, DwmCloaked, out cloaked, sizeof(int)) == 0 && cloaked != 0) return null;
        var text = new StringBuilder(1024);
        if (GetClassName(w, text, text.Capacity) == 0 || ShellClasses.Contains(text.ToString())) return null;
        if (GetWindowText(w, text, text.Capacity) == 0) return null;
        string title = text.ToString().Trim();
        return title.Length == 0 ? null : title;
    }

    static string ImagePath(uint pid)
    {
        IntPtr handle = OpenProcess(QueryLimited, false, pid);
        if (handle == IntPtr.Zero) return "";
        try {
            var path = new StringBuilder(32768);
            int length = path.Capacity;
            return QueryFullProcessImageName(handle, 0, path, ref length) ? path.ToString() : "";
        } finally { CloseHandle(handle); }
    }

    [DllImport("dwmapi.dll", EntryPoint="DwmGetWindowAttribute")]
    static extern int FrameBounds(IntPtr w, int attribute, out Rect frame, int size);
    static object FrontFrame()
    {
        IntPtr w = GetForegroundWindow();
        uint pid;
        Rect r;
        if (w == IntPtr.Zero || IsIconic(w) || !IsWindowVisible(w) ||
            GetWindowThreadProcessId(w, out pid) == 0) return null;
        var name = new StringBuilder(256);
        GetClassName(w, name, name.Capacity);
        if (ShellClasses.Contains(name.ToString()) || name.ToString() == "#32768") return null;
        if (FrameBounds(w, 9, out r, Marshal.SizeOf(typeof(Rect))) != 0 && !GetWindowRect(w, out r)) return null;
        return new { pid, left=r.Left, top=r.Top, right=r.Right, bottom=r.Bottom, fullscreen=IsFullscreen(w) };
    }

    static bool IsFullscreen(IntPtr w)
    {
        const int GwlStyle = -16, Caption = 0x00c00000;
        Rect bounds;
        if (IsIconic(w) || (GetWindowLong(w, GwlStyle) & Caption) == Caption ||
            !GetWindowRect(w, out bounds)) return false;
        Rectangle screen = Screen.FromHandle(w).Bounds;
        return bounds.Left == screen.Left && bounds.Top == screen.Top &&
            bounds.Right == screen.Right && bounds.Bottom == screen.Bottom;
    }

    static List<object> ListWindows()
    {
        var windows = new List<object>();
        var handles = new HashSet<IntPtr>();
        var paths = new Dictionary<uint, string>();
        EnumWindows(delegate(IntPtr w, IntPtr unused) {
            string title = Title(w);
            uint pid;
            if (title != null && GetWindowThreadProcessId(w, out pid) != 0) {
                handles.Add(w);
                string path;
                if (!paths.TryGetValue(pid, out path)) paths[pid] = path = ImagePath(pid);
                windows.Add(new { hwnd = w.ToInt64().ToString(CultureInfo.InvariantCulture), pid, path, title,
                    maximized = IsZoomed(w), fullscreen = IsFullscreen(w) });
            }
            return true;
        }, IntPtr.Zero);
        listed = handles;
        return windows;
    }

    static bool Toggle(string value)
    {
        long id;
        if (!long.TryParse(value, NumberStyles.None, CultureInfo.InvariantCulture, out id)) return false;
        IntPtr w = new IntPtr(id);
        if (Title(w) == null) return false;
        bool iconic = IsIconic(w);
        if (!iconic && GetForegroundWindow() == w) return ShowWindowAsync(w, Minimize);
        if (iconic && !ShowWindowAsync(w, Restore)) return false;
        return SetForegroundWindow(w) || GetForegroundWindow() == w;
    }

    static bool MinimizeWindow(IntPtr w)
    {
        uint pid;
        if (IsIconic(w) || Title(w) == null || GetWindowThreadProcessId(w, out pid) == 0) return false;
        string name = System.IO.Path.GetFileNameWithoutExtension(ImagePath(pid)).ToLowerInvariant();
        switch (name) {
            case "": case "lumadock": case "luma-dock": case "electron": case "mydock":
            case "dock": case "dock_64": case "shellexperiencehost": case "startmenuexperiencehost":
            case "searchhost": case "textinputhost": case "lockapp": case "systemsettingsbroker":
                return false;
        }
        return ShowWindowAsync(w, Minimize);
    }

    static bool MinimizeAll()
    {
        return EnumWindows(delegate(IntPtr w, IntPtr unused) {
            MinimizeWindow(w);
            return true;
        }, IntPtr.Zero);
    }

    // DWM requires a destination in this process. Use an owned non-activating
    // popup, aligned to the Electron client's physical pixel coordinates.
    sealed class PreviewWindow : Form {
        protected override bool ShowWithoutActivation { get { return true; } }
        protected override CreateParams CreateParams {
            get {
                var cp = base.CreateParams;
                cp.ExStyle |= ExNoActivate | ExToolWindow | 0x20; // WS_EX_TRANSPARENT
                return cp;
            }
        }
        protected override void WndProc(ref Message m) {
            if (m.Msg == 0x84) { m.Result = new IntPtr(-1); return; } // HTTRANSPARENT
            base.WndProc(ref m);
        }
    }
    sealed class OwnerHandle : IWin32Window {
        public IntPtr Handle { get; set; }
    }
    static PreviewWindow popup;
    static IntPtr thumbnail;

    // This path is only invoked by a deliberate Dock click. Never change the
    // system animation preference or intercept other applications' messages.
    static bool Animate(string line)
    {
        string[] args = line.Split(' ');
        long id;
        if (args.Length != 5 || !long.TryParse(args[1], out id)) return false;
        IntPtr w = new IntPtr(id);
        Unpreview();
        if (w != GetForegroundWindow() || IsIconic(w)) return Toggle(args[1]);
        if (Title(w) == null) return false;
        bool posted = false;
        try {
            IntPtr dock = new IntPtr(long.Parse(args[2], CultureInfo.InvariantCulture));
            var target = new Point(int.Parse(args[3]), int.Parse(args[4]));
            Rect r;
            if (dock == w || !IsWindowVisible(dock) || !ClientToScreen(dock, ref target) ||
                !GetWindowRect(w, out r) || r.Right <= r.Left || r.Bottom <= r.Top) return Toggle(args[1]);
            int width = r.Right - r.Left, height = r.Bottom - r.Top;
            popup = new PreviewWindow { FormBorderStyle = FormBorderStyle.None, ShowInTaskbar = false,
                StartPosition = FormStartPosition.Manual, BackColor = Color.Black, AutoScaleMode = AutoScaleMode.None,
                TopMost = true, Bounds = new Rectangle(r.Left, r.Top, width, height) };
            var props = new ThumbnailProperties { Flags = 1 | 4 | 8, Right = width, Bottom = height, Opacity = 255, Visible = 1 };
            if (DwmRegisterThumbnail(popup.Handle, w, out thumbnail) != 0 ||
                DwmUpdateThumbnailProperties(thumbnail, ref props) != 0) return Toggle(args[1]);
            popup.Show();
            popup.Update();
            if (GetForegroundWindow() != w || IsIconic(w)) return Toggle(args[1]);
            posted = ShowWindowAsync(w, Minimize);
            if (!posted) return Toggle(args[1]);
            var clock = System.Diagnostics.Stopwatch.StartNew();
            double finalScale = Math.Min(1.0, 20.0 / Math.Max(width, height));
            while (clock.ElapsedMilliseconds < 220) {
                double t = clock.Elapsed.TotalMilliseconds / 220.0;
                double progress = t * t * (3 - 2 * t);
                double scale = 1 - progress * (1 - finalScale);
                props.Right = Math.Max(1, (int)Math.Round(width * scale));
                props.Bottom = Math.Max(1, (int)Math.Round(height * scale));
                int x = (int)Math.Round(r.Left * (1 - progress) + (target.X - width * finalScale / 2) * progress);
                int y = (int)Math.Round(r.Top * (1 - progress) + (target.Y - height * finalScale / 2) * progress);
                popup.SetBounds(x, y, props.Right, props.Bottom);
                if (DwmUpdateThumbnailProperties(thumbnail, ref props) != 0) break;
                popup.Update();
                Thread.Sleep(8);
            }
            return true;
        } catch (Exception) {
            // After a successful minimize request, a second toggle could restore it.
            return posted || Toggle(args[1]);
        } finally { Unpreview(); }
    }

    static bool Unpreview()
    {
        if (thumbnail != IntPtr.Zero) DwmUnregisterThumbnail(thumbnail);
        thumbnail = IntPtr.Zero;
        if (popup != null) popup.Dispose();
        popup = null;
        return true;
    }

    static bool Preview(string line)
    {
        Unpreview();
        string[] parts = line.Split(' ');
        if (parts.Length != 7) return false;
        IntPtr source = new IntPtr(long.Parse(parts[1], CultureInfo.InvariantCulture));
        IntPtr owner = new IntPtr(long.Parse(parts[2], CultureInfo.InvariantCulture));
        var point = new Point(int.Parse(parts[3]), int.Parse(parts[4]));
        int width = int.Parse(parts[5]), height = int.Parse(parts[6]);
        if (source == owner || Title(source) == null || !IsWindowVisible(owner) || IsIconic(owner)
            || !ClientToScreen(owner, ref point) || width < 1 || width > 16384 || height < 1 || height > 16384) return false;
        bool ready = false;
        try {
            popup = new PreviewWindow { FormBorderStyle = FormBorderStyle.None, ShowInTaskbar = false,
                StartPosition = FormStartPosition.Manual, BackColor = Color.Black, AutoScaleMode = AutoScaleMode.None };
            Size sourceSize;
            if (DwmRegisterThumbnail(popup.Handle, source, out thumbnail) != 0 ||
                DwmQueryThumbnailSourceSize(thumbnail, out sourceSize) != 0 ||
                sourceSize.Width <= 0 || sourceSize.Height <= 0) return false;
            double scale = Math.Min((double)width / sourceSize.Width, (double)height / sourceSize.Height);
            int w = Math.Max(1, (int)Math.Round(sourceSize.Width * scale));
            int h = Math.Max(1, (int)Math.Round(sourceSize.Height * scale));
            popup.SetBounds(point.X + (width - w) / 2, point.Y + (height - h) / 2, w, h);
            var props = new ThumbnailProperties { Flags = 1 | 4 | 8, Right = w, Bottom = h, Opacity = 255, Visible = 1 };
            if (DwmUpdateThumbnailProperties(thumbnail, ref props) != 0) return false;
            popup.TopMost = true;
            popup.Show(new OwnerHandle { Handle = owner });
            ready = true;
            return true;
        } finally { if (!ready) Unpreview(); }
    }

    delegate void WinEventProc(IntPtr hook, uint kind, IntPtr w, int obj, int child, uint thread, uint time);
    [DllImport("user32.dll")] static extern IntPtr SetWinEventHook(uint first, uint last, IntPtr module,
        WinEventProc callback, uint pid, uint thread, uint flags);
    [DllImport("user32.dll")] static extern bool UnhookWinEvent(IntPtr hook);
    [DllImport("user32.dll")] static extern IntPtr GetAncestor(IntPtr w, uint flags);
    const uint Foreground = 3, MoveEnd = 11, MinStart = 0x16, MinEnd = 0x17,
        Destroy = 0x8001, Show = 0x8002, Hide = 0x8003, Location = 0x800b,
        Name = 0x800c, Cloaked = 0x8017, Uncloaked = 0x8018;
    static readonly List<IntPtr> hooks = new List<IntPtr>();
    static readonly WinEventProc onWindow = OnWindow;
    static volatile HashSet<IntPtr> listed = new HashSet<IntPtr>();
    static System.Windows.Forms.Timer changes;
    static bool listChanged;
    const uint OutOfContextSkipOwnProcess = 2;
    static IntPtr locationHook;
    static uint locationThread;

    // Location events also cover every moving child control. Receive them only
    // from the foreground GUI thread, even if background windows are animating.
    static bool FollowForeground()
    {
        uint pid;
        uint thread = GetWindowThreadProcessId(GetForegroundWindow(), out pid);
        if (thread == locationThread) return true;
        if (locationHook != IntPtr.Zero) UnhookWinEvent(locationHook);
        locationThread = thread;
        locationHook = thread == 0 ? IntPtr.Zero :
            SetWinEventHook(Location, Location, IntPtr.Zero, onWindow, 0, thread, OutOfContextSkipOwnProcess);
        return thread == 0 || locationHook != IntPtr.Zero;
    }

    static void OnWindow(IntPtr hook, uint kind, IntPtr w, int obj, int child, uint thread, uint time)
    {
        if (obj != 0 || child != 0 || w == IntPtr.Zero) return;
        if (kind == Location) {
            if (w != GetForegroundWindow()) return;
        } else {
            // A destroyed HWND can no longer be queried. Ignore the many child
            // controls created and discarded by other applications.
            if (kind == Destroy || kind == Hide || kind == Cloaked) {
                if (!listed.Contains(w)) return;
            } else if (kind != Foreground && GetAncestor(w, 2) != w) return;
            if ((kind == Show || kind == Name) && !listed.Contains(w) && Title(w) == null) return;
            if (kind == Foreground && !FollowForeground()) {
                StopWatching();
                try { Console.WriteLine("{\"event\":\"unavailable\"}"); }
                catch (System.IO.IOException) {}
                return;
            }
            listChanged = true;
        }
        // Don't restart the timer during a continuous drag.
        if (!changes.Enabled) changes.Start();
    }

    static void StopWatching()
    {
        foreach (var hook in hooks) UnhookWinEvent(hook);
        hooks.Clear();
        if (locationHook != IntPtr.Zero) UnhookWinEvent(locationHook);
        locationHook = IntPtr.Zero;
        if (changes != null) changes.Dispose();
    }

    static void Watch()
    {
        changes = new System.Windows.Forms.Timer { Interval = 75 };
        changes.Tick += delegate {
            changes.Stop();
            bool list = listChanged;
            listChanged = false;
            try { Console.WriteLine(list ? "{\"event\":\"windows\"}" : "{\"event\":\"frame\"}"); }
            catch (System.IO.IOException) {}
        };
        foreach (uint kind in new [] { Foreground, MoveEnd, MinStart, MinEnd, Destroy, Show,
                                       Hide, Name, Cloaked, Uncloaked }) {
            IntPtr hook = SetWinEventHook(kind, kind, IntPtr.Zero, onWindow, 0, 0, OutOfContextSkipOwnProcess);
            if (hook == IntPtr.Zero) {
                StopWatching();
                return;
            }
            hooks.Add(hook);
        }
        if (!FollowForeground()) {
            StopWatching();
            return;
        }
        Console.WriteLine("{\"event\":\"watching\"}");
    }

    [StructLayout(LayoutKind.Sequential, Pack=8)]
    struct BinInfo { public uint size; public long bytes, count; }

    [DllImport("shell32.dll", CharSet=CharSet.Unicode)]
    static extern int SHQueryRecycleBinW(string root, ref BinInfo info);
    [DllImport("shell32.dll", CharSet=CharSet.Unicode)]
    static extern int SHEmptyRecycleBinW(IntPtr owner, string root, uint flags);
    [DllImport("user32.dll")] static extern bool LockWorkStation();
    [DllImport("powrprof.dll")]
    [return: MarshalAs(UnmanagedType.U1)]
    static extern bool SetSuspendState([MarshalAs(UnmanagedType.U1)] bool hibernate,
        [MarshalAs(UnmanagedType.U1)] bool force, [MarshalAs(UnmanagedType.U1)] bool disableWake);
    // INPUT's union must also fit MOUSEINPUT, even for keyboard-only batches.
    [StructLayout(LayoutKind.Sequential)]
    internal struct MouseInput {
        public int x, y;
        public uint data, flags, time;
        public UIntPtr extra;
    }
    [StructLayout(LayoutKind.Sequential)]
    internal struct KeyboardInput {
        public ushort key, scan;
        public uint flags, time;
        public UIntPtr extra;
    }
    [StructLayout(LayoutKind.Explicit)]
    internal struct InputData {
        [FieldOffset(0)] public MouseInput mouse;
        [FieldOffset(0)] public KeyboardInput keyboard;
    }
    [StructLayout(LayoutKind.Sequential)]
    internal struct Input { public uint type; public InputData data; }

    [DllImport("user32.dll")] static extern short GetAsyncKeyState(int key);
    [DllImport("user32.dll")] static extern uint SendInput(uint count, [In] Input[] inputs, int size);

    static BinInfo? QueryBin()
    {
        var info = new BinInfo { size = (uint)Marshal.SizeOf(typeof(BinInfo)) };
        if (SHQueryRecycleBinW(null, ref info) < 0) return null;
        return info;
    }

    static object TrashInfo()
    {
        var info = QueryBin();
        if (!info.HasValue) return null;
        return new { bytes = info.Value.bytes, count = info.Value.count };
    }

    internal static int EmptyTrash(long? count, Func<int> empty)
    {
        if (count == 0) return 0;
        const int Unexpected = unchecked((int)0x8000FFFF);
        int result = empty();
        // Explorer can empty the bin between the query and the shell call.
        return result >= 0 || result == Unexpected ? 0 : 1;
    }

    internal static bool ModifierHeld(Func<int, short> read)
    {
        return read(0x10) < 0 || read(0x11) < 0 || read(0x12) < 0 || // Shift, Ctrl, Alt
               read(0x5B) < 0 || read(0x5C) < 0;                  // Left or right Win
    }

    static Input Key(ushort key, uint flags)
    {
        return new Input { type = 1, data = new InputData {
            keyboard = new KeyboardInput { key = key, flags = flags }
        }};
    }

    internal static Input[] NotificationKeys(byte key)
    {
        const uint extended = 1, up = 2;
        return new[] { Key(0x5B, extended), Key(key, 0), Key(key, up), Key(0x5B, extended | up) };
    }

    static bool Notifications(byte key)
    {
        var keys = NotificationKeys(key);
        int size = Marshal.SizeOf(typeof(Input));
        if (ModifierHeld(GetAsyncKeyState) || GetAsyncKeyState(key) < 0) return false;
        uint sent = SendInput((uint)keys.Length, keys, size);
        if (sent == keys.Length) return true;
        if (sent > 0) {
            // Release only keys pressed by a partially accepted batch.
            var release = sent == 2 ? new[] { keys[2], keys[3] } : new[] { keys[3] };
            SendInput((uint)release.Length, release, size);
        }
        return false;
    }

    [STAThread]
    static void Main(string[] args)
    {
        if (args.Length == 1 && args[0] == "--sleep") {
            Environment.ExitCode = SetSuspendState(false, false, false) ? 0 : 1;
            return;
        }
        if (args.Length == 1 && args[0] == "--empty-trash") {
            // The parent has already requested explicit confirmation.
            var info = QueryBin();
            Environment.ExitCode = EmptyTrash(info.HasValue ? (long?)info.Value.count : null,
                () => SHEmptyRecycleBinW(IntPtr.Zero, null, 1 | 2 | 4));
            return;
        }
        try { SetThreadDpiAwarenessContext(new IntPtr(-4)); } catch (EntryPointNotFoundException) {}
        PipeConsole.Connect();
        using (var bar = new AppBarWindow())
        using (var dispatcher = new Control()) {
            dispatcher.CreateControl();
            if (Array.IndexOf(args, "--watch") >= 0) Watch();
            ThreadPool.QueueUserWorkItem(delegate {
                try { ReadCommands(dispatcher, bar); }
                catch (System.IO.IOException) { /* Parent pipe closed. */ }
                finally { dispatcher.BeginInvoke(new Action(Application.ExitThread)); }
            });
            Application.Run();
            StopWatching();
            Unpreview();
        }
    }

    // Limit registry reads to Luma Dock's current and legacy per-user startup entries.
    static object LoginPaths()
    {
        var paths = new Dictionary<string,string>();
        using (var run = Microsoft.Win32.Registry.CurrentUser.OpenSubKey(@"Software\Microsoft\Windows\CurrentVersion\Run"))
        {
            if (run != null) foreach (var name in new [] { "LumaDock.Desktop", "electron.app.Electron" })
            {
                var command = run.GetValue(name) as string;
                if (String.IsNullOrWhiteSpace(command)) continue;
                var path = command.Trim().Trim('"');
                if (path.IndexOf('"') < 0 && System.IO.Path.IsPathRooted(path) &&
                    String.Equals(System.IO.Path.GetFileName(path), "LumaDock.exe", StringComparison.OrdinalIgnoreCase))
                    paths[name] = path;
            }
        }
        return paths;
    }

    static void ReadCommands(Control dispatcher, AppBarWindow bar)
    {
        try { SetThreadDpiAwarenessContext(new IntPtr(-4)); } catch (EntryPointNotFoundException) {}
        var json = new JavaScriptSerializer();
        string line;
        while ((line = Console.ReadLine()) != null) {
            try {
                if (line.StartsWith("bar ", StringComparison.Ordinal))
                    Console.WriteLine((bool)dispatcher.Invoke(new Func<bool>(() => bar.Command(line))) ? "true" : "false");
                else if (line == "list") Console.WriteLine(json.Serialize(ListWindows()));
                else if (line == "login-paths") Console.WriteLine(json.Serialize(LoginPaths()));
                else if (line == "front-frame") Console.WriteLine(json.Serialize(FrontFrame()));
                else if (line == "foreground") Console.WriteLine(json.Serialize(GetForegroundWindow().ToInt64().ToString(CultureInfo.InvariantCulture)));
                else if (line == "trash-info") Console.WriteLine(json.Serialize(TrashInfo()));
                else if (line == "lock") Console.WriteLine(LockWorkStation() ? "true" : "false");
                else if (line == "notifications11" || line == "notifications10") {
                    Console.WriteLine(Notifications((byte)(line == "notifications11" ? 'N' : 'A')) ? "true" : "false");
                }
                else if (line == "minimize-all") Console.WriteLine(MinimizeAll() ? "true" : "false");
                else if (line.StartsWith("animate ", StringComparison.Ordinal))
                    Console.WriteLine((bool)dispatcher.Invoke(new Func<bool>(() => Animate(line))) ? "true" : "false");
                else if (line == "unpreview" || line.StartsWith("preview ", StringComparison.Ordinal))
                    Console.WriteLine((bool)dispatcher.Invoke(new Func<bool>(() => line == "unpreview" ? Unpreview() : Preview(line))) ? "true" : "false");
                else Console.WriteLine(line.StartsWith("toggle ", StringComparison.Ordinal) && Toggle(line.Substring(7)) ? "true" : "false");
            } catch (Exception) {
                Console.WriteLine(line == "list" ? "[]" : "false");
            }
        }
    }
}
