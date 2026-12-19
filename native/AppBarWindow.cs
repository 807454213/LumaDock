using System;
using System.Drawing;
using System.Runtime.InteropServices;
using System.Windows.Forms;
using System.Web.Script.Serialization;

// A separate, never shown HWND on WindowHost's per-monitor DPI-aware STA.
// All registration, callbacks and disposal run on that same UI thread.
internal sealed class AppBarWindow : Form
{
    [StructLayout(LayoutKind.Sequential)]
    struct Rect { public int left, top, right, bottom; }

    [StructLayout(LayoutKind.Sequential)]
    struct Data {
        public int size;
        public IntPtr hwnd;
        public uint callback, edge;
        public Rect rect;
        public IntPtr param;
    }

    [DllImport("shell32.dll")] static extern UIntPtr SHAppBarMessage(uint message, ref Data data);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int RegisterWindowMessage(string name);
    [DllImport("user32.dll")] static extern IntPtr RegisterPowerSettingNotification(IntPtr hwnd, ref Guid setting, uint flags);
    [DllImport("user32.dll")] static extern bool UnregisterPowerSettingNotification(IntPtr registration);
    static readonly Guid SessionDisplay = new Guid("2B84C20E-AD23-4DDF-93DB-05FFBD7EFCA5");
    IntPtr power;
    bool dimmed;

    const uint NewBar = 0, RemoveBar = 1, QueryPos = 2, SetPos = 3;
    const int Callback = 0x8000 + 127;
    readonly int taskbar = RegisterWindowMessage("TaskbarCreated");
    readonly Timer timer = new Timer { Interval = 150 };
    readonly JavaScriptSerializer json = new JavaScriptSerializer();
    Data data;
    bool registered, allocated;
    int x, y, pixels, token;
    Rect last;

    internal AppBarWindow()
    {
        ShowInTaskbar = false;
        FormBorderStyle = FormBorderStyle.None;
        AutoScaleMode = AutoScaleMode.None;
        timer.Tick += delegate { Place(); };
        // Hidden forms do not create a handle on their own. Listen for display
        // wake even when no bar is requested. Only Place registers an AppBar.
        if (!IsHandleCreated) CreateHandle();
    }

    protected override void OnHandleCreated(EventArgs e)
    {
        base.OnHandleCreated(e);
        var setting = SessionDisplay;
        power = RegisterPowerSettingNotification(Handle, ref setting, 0);
    }

    protected override void OnHandleDestroyed(EventArgs e)
    {
        if (power != IntPtr.Zero) UnregisterPowerSettingNotification(power);
        power = IntPtr.Zero;
        base.OnHandleDestroyed(e);
    }

    protected override void WndProc(ref Message m)
    {
        // WM_POWERBROADCAST / PBT_POWERSETTINGCHANGE. A monitor can wake
        // without a system resume or a session unlock.
        if (m.Msg == 0x218 && m.WParam.ToInt32() == 0x8013 && m.LParam != IntPtr.Zero &&
            (Guid)Marshal.PtrToStructure(m.LParam, typeof(Guid)) == SessionDisplay &&
            Marshal.ReadInt32(m.LParam, 16) == 4) {
            bool on = Marshal.ReadInt32(m.LParam, 20) == 1;
            if (on && dimmed) Report(new { @event = "screen-on" });
            dimmed = !on;
        }
        bool restarted = m.Msg == taskbar && taskbar != 0;
        if (pixels > 0 && (restarted || m.Msg == 0x007e || (m.Msg == Callback && m.WParam.ToInt32() == 1))) {
            if (restarted) Remove();
            timer.Stop();
            timer.Start();
        }
        base.WndProc(ref m);
    }

    void Remove()
    {
        bool hadBar = registered;
        registered = allocated = false;
        if (hadBar) SHAppBarMessage(RemoveBar, ref data);
    }

    void Release()
    {
        pixels = 0;
        timer.Stop();
        Remove();
    }

    protected override void Dispose(bool disposing)
    {
        if (disposing && !IsDisposed) {
            Release();
            timer.Dispose();
        }
        base.Dispose(disposing);
    }

    static bool Same(Rect a, Rect b)
    {
        return a.top == b.top && a.bottom == b.bottom && a.left == b.left && a.right == b.right;
    }

    void Report(object message)
    {
        try { Console.WriteLine(json.Serialize(message)); }
        catch (System.IO.IOException) { Release(); }
    }

    void Place()
    {
        timer.Stop();
        if (pixels == 0) return;
        if (!registered) {
            data = new Data { size = Marshal.SizeOf(typeof(Data)), hwnd = Handle, callback = Callback, edge = 1 };
            registered = SHAppBarMessage(NewBar, ref data) != UIntPtr.Zero;
        }
        if (registered) {
            var b = Screen.FromPoint(new Point(x, y)).Bounds;
            data.rect = new Rect { left = b.Left, top = b.Top, right = b.Right, bottom = b.Bottom };
            SHAppBarMessage(QueryPos, ref data);
            data.rect.bottom = data.rect.top + pixels;
            if (allocated && Same(last, data.rect)) return;
            if (SHAppBarMessage(SetPos, ref data) != UIntPtr.Zero) {
                last = data.rect;
                allocated = true;
                int width = last.right - last.left, height = last.bottom - last.top;
                SetBounds(last.left, last.top, width, height);
                Report(new { @event = "bar", token, x = last.left, y = last.top, width, height });
                return;
            }
        }
        Release();
        Report(new { @event = "bar", token, failed = true });
    }

    internal bool Command(string line)
    {
        if (line == "bar off") { Release(); return true; }
        var parts = line.Split(' ');
        int next, xx, yy, height;
        if (parts.Length != 5 || !int.TryParse(parts[1], out next) ||
            !int.TryParse(parts[2], out xx) || !int.TryParse(parts[3], out yy) ||
            !int.TryParse(parts[4], out height) || height < 1 || height > 512) return false;
        if (x != xx || y != yy) Release();
        token = next;
        x = xx;
        y = yy;
        pixels = height;
        allocated = false;
        Place();
        return registered;
    }
}
