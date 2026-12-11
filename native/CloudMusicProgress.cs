using System;
using System.Collections;
using System.Collections.Generic;
using System.Diagnostics;
using System.IO;
using System.Runtime.InteropServices;
using System.Text;
using System.Threading;
using System.Web.Script.Serialization;
using Accessibility;

// CloudMusic 3.x exposes its playback strip through Chromium's MSAA tree.
// Only interact with that named control in the matching player's own window.
internal static class CloudMusicProgress
{
    const string ProgressName = "播放进度调节";
    [StructLayout(LayoutKind.Sequential)] struct Point { public int X, Y; }
    [StructLayout(LayoutKind.Sequential)] struct Rect { public int Left, Top, Right, Bottom; }
    [DllImport("user32", CharSet=CharSet.Unicode)] static extern IntPtr FindWindowEx(IntPtr parent, IntPtr after, string cls, string title);
    [DllImport("user32", CharSet=CharSet.Unicode)] static extern int GetWindowText(IntPtr hwnd, StringBuilder text, int size);
    [DllImport("user32")] static extern uint GetWindowThreadProcessId(IntPtr hwnd, out int processId);
    [DllImport("user32")] static extern IntPtr SetThreadDpiAwarenessContext(IntPtr context);
    [DllImport("user32")] static extern bool ScreenToClient(IntPtr hwnd, ref Point point);
    [DllImport("user32")] static extern bool GetClientRect(IntPtr hwnd, out Rect rect);
    [DllImport("user32")] static extern bool PostMessage(IntPtr hwnd, uint message, IntPtr w, IntPtr l);
    [DllImport("oleacc")] static extern int AccessibleObjectFromWindow(IntPtr hwnd, uint id, ref Guid iid, [MarshalAs(UnmanagedType.Interface)] out object result);
    [DllImport("oleacc")] static extern int AccessibleChildren(IAccessible parent, int start, int count,
        [Out, MarshalAs(UnmanagedType.LPArray, SizeParamIndex=2)] object[] children, out int obtained);

    static IntPtr renderer;
    static IAccessible progress;
    static DateTime nextSearch;
    static readonly string queueFile = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData),
        @"NetEase\CloudMusic\webdata\file\playingList");
    static string lastTitle, lastArtist;
    static DateTime lastWrite;
    static double duration;

    public static bool IsSource(string source) { return String.Equals(source, "cloudmusic.exe", StringComparison.OrdinalIgnoreCase); }

    static IntPtr FindRenderer(string title)
    {
        if (String.IsNullOrWhiteSpace(title)) return IntPtr.Zero;
        var hwnd = IntPtr.Zero;
        var text = new StringBuilder(1024);
        while ((hwnd = FindWindowEx(IntPtr.Zero, hwnd, "OrpheusBrowserHost", null)) != IntPtr.Zero) {
            GetWindowText(hwnd, text, text.Capacity);
            if (!text.ToString().StartsWith(title + " - ", StringComparison.OrdinalIgnoreCase)) continue;
            int pid;
            GetWindowThreadProcessId(hwnd, out pid);
            using (var process = Process.GetProcessById(pid)) {
                if (!String.Equals(process.ProcessName, "cloudmusic", StringComparison.OrdinalIgnoreCase)) continue;
            }
            var view = hwnd;
            foreach (var cls in new[]{"CefBrowserWindow","Chrome_WidgetWin_0","Chrome_RenderWidgetHostHWND"}) {
                view = FindWindowEx(view, IntPtr.Zero, cls, null);
                if (view == IntPtr.Zero) break;
            }
            if (view != IntPtr.Zero) return view;
        }
        return IntPtr.Zero;
    }

    static object[] Children(IAccessible node)
    {
        int count = Math.Min(256, node.accChildCount), got;
        var children = new object[count];
        if (count > 0 && AccessibleChildren(node, 0, count, children, out got) >= 0) Array.Resize(ref children, got);
        return children;
    }

    static IAccessible FindProgress(IAccessible node, int depth, ref int budget)
    {
        if (--budget < 0 || depth > 20) return null;
        if (node.get_accName(0) == ProgressName) return node;
        var children = Children(node);
        // The playback toolbar follows the content; skip the song list in the usual layout.
        for (int i = children.Length - 1; i >= 0 && budget > 0; i--) {
            var child = children[i] as IAccessible;
            if (child == null) continue;
            var found = FindProgress(child, depth + 1, ref budget);
            if (found != null) return found;
        }
        return null;
    }

    static bool Geometry(string title, out Rect bar, out double fraction)
    {
        bar = new Rect(); fraction = 0;
        var view = FindRenderer(title);
        if (view == IntPtr.Zero) return false;
        if (view != renderer) { renderer = view; progress = null; nextSearch = DateTime.MinValue; }
        if (progress == null) {
            if (DateTime.UtcNow < nextSearch) return false;
            nextSearch = DateTime.UtcNow.AddSeconds(3);
            var iid = typeof(IAccessible).GUID;
            object root;
            if (AccessibleObjectFromWindow(view, 0xfffffffc, ref iid, out root) != 0 || !(root is IAccessible)) return false;
            int budget = 300;
            progress = FindProgress((IAccessible)root, 0, ref budget);
            if (progress == null) return false;
        }
        try {
            int x,y,w,h;
            progress.accLocation(out x, out y, out w, out h, 0);
            if (progress.get_accName(0) != ProgressName || w < 80 || h < 1 || h > 30) { progress = null; return false; }
            // Hit area, full rail and elapsed fill are separate accessible children.
            var parts = Children(progress);
            if (parts.Length < 3 || !(parts[1] is IAccessible) || !(parts[2] is IAccessible)) return false;
            int rx,ry,rw,rh,fx,fy,fw,fh;
            ((IAccessible)parts[1]).accLocation(out rx,out ry,out rw,out rh,0);
            ((IAccessible)parts[2]).accLocation(out fx,out fy,out fw,out fh,0);
            if (Math.Abs(rx-x)>2 || Math.Abs(ry-y)>2 || Math.Abs(rw-w)>2 || rh!=h ||
                fw<0 || fw>w+1 || (fw>0 && (Math.Abs(fx-x)>2 || Math.Abs(fy-y)>2 || fh!=h))) return false;
            bar.Left=x; bar.Top=y; bar.Right=x+w; bar.Bottom=y+h;
            fraction=Math.Min(1,(double)fw/w);
            return true;
        } catch { progress=null; return false; }
    }

    static double TrackDuration(string title, string artist)
    {
        try {
            var info = new FileInfo(queueFile);
            if (!info.Exists || info.Length > 16*1024*1024) return 0;
            if (lastWrite==info.LastWriteTimeUtc && lastTitle==title && lastArtist==artist) return duration;
            var json = new JavaScriptSerializer { MaxJsonLength=16*1024*1024 };
            string raw;
            using (var stream=new FileStream(queueFile,FileMode.Open,FileAccess.Read,FileShare.ReadWrite|FileShare.Delete))
            using (var reader=new StreamReader(stream)) raw=reader.ReadToEnd();
            var data=json.Deserialize<Dictionary<string,object>>(raw);
            double match=0;
            foreach (Dictionary<string,object> item in (IEnumerable)data["list"]) {
                if (!item.ContainsKey("track")) continue;
                var t=item["track"] as Dictionary<string,object>;
                if (t==null || !t.ContainsKey("name") || !String.Equals(t["name"] as string,title,StringComparison.OrdinalIgnoreCase) ||
                    !t.ContainsKey("artists") || !t.ContainsKey("duration")) continue;
                var names=new List<string>();
                foreach (Dictionary<string,object> a in (IEnumerable)t["artists"]) names.Add(Convert.ToString(a["name"]));
                if (!String.Equals(String.Join("/",names),artist,StringComparison.OrdinalIgnoreCase) &&
                    (names.Count==0 || !String.Equals(names[0],artist,StringComparison.OrdinalIgnoreCase))) continue;
                double seconds=Convert.ToDouble(t["duration"])/1000;
                if (match>0 && match!=seconds) { match=0; break; }
                match=seconds;
            }
            lastTitle=title;lastArtist=artist;lastWrite=info.LastWriteTimeUtc;duration=match;
            return duration;
        } catch { return 0; }
    }

    public static bool Read(string title,string artist,out double length,out double fraction)
    {
        length=0;fraction=0;
        var dpi=SetThreadDpiAwarenessContext(new IntPtr(-4));
        try {
            Rect bar;
            if (!Geometry(title,out bar,out fraction)) return false;
            length=TrackDuration(title,artist);
            return true;
        } catch { return false; }
        finally { if(dpi!=IntPtr.Zero) SetThreadDpiAwarenessContext(dpi); }
    }

    public static bool Seek(string title,double fraction)
    {
        if (!(fraction>=0 && fraction<=1)) return false;
        var dpi=SetThreadDpiAwarenessContext(new IntPtr(-4));
        try {
            Rect bar, client; double previous;
            if (!Geometry(title,out bar,out previous)) return false;
            var point=new Point { X=bar.Left+(int)Math.Round((bar.Right-bar.Left-1)*fraction), Y=(bar.Top+bar.Bottom)/2 };
            if (!ScreenToClient(renderer,ref point) || !GetClientRect(renderer,out client) ||
                point.X<0 || point.X>=client.Right || point.Y<0 || point.Y>=client.Bottom || point.X>32767 || point.Y>32767) return false;
            var l=new IntPtr((point.Y<<16)|point.X);
            PostMessage(renderer,0x200,IntPtr.Zero,l);
            if (!PostMessage(renderer,0x201,new IntPtr(1),l) || !PostMessage(renderer,0x202,IntPtr.Zero,l)) return false;
            for (int i=0;i<10;i++) {
                Thread.Sleep(60);
                double actual;
                if (Geometry(title,out bar,out actual) && Math.Abs(actual-fraction)<=0.012) return true;
            }
            return false;
        } catch { return false; }
        finally { if(dpi!=IntPtr.Zero) SetThreadDpiAwarenessContext(dpi); }
    }
}
