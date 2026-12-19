using System;
using System.Runtime.InteropServices;

// Built only by the Windows regression suite, alongside the production helpers.
// No device is written to, no keys are sent and the real trash is never emptied.
internal static partial class Audio
{
    public static void TestMixer()
    {
        var primary = new AppLevel { id = "same", defaultOutput = true, value = 31 };
        var other = new AppLevel { id = "same", value = 77 };
        Check(ChooseSession(other, primary) == primary, "idle default wins");
        Check(ChooseSession(primary, other) == primary, "enumeration order");
        other.active = true;
        Check(ChooseSession(primary, other) == other, "playing secondary wins");
        Check(ChooseSession(other, primary) == other, "idle default cannot mask playback");
        primary.active = true;
        Check(ChooseSession(other, primary) == primary, "active tie");
        Check(MixerError(true, false, false, false) == null, "empty list on readable endpoint");
        Check(MixerError(false, false, false, false) != null, "no readable endpoints");
        Check(MixerError(true, true, true, false) == null, "unrelated secondary failure");
        Check(MixerError(true, true, false, false) != null, "target gone");
        Check(MixerError(true, true, true, true) != null, "one target session failed");
    }

    static void Check(bool condition, string label)
    {
        if (!condition) throw new Exception(label);
    }
}

internal static class NativeRegression
{
    static void Check(bool condition, string label)
    {
        if (!condition) throw new Exception(label);
    }

    [DllImport("user32.dll", CharSet = CharSet.Unicode)]
    static extern IntPtr SendMessage(IntPtr hwnd, uint message, IntPtr wParam, IntPtr lParam);

    // Send only to the hidden test HWND. Do not change display power or the user's work area.
    static void TestBarMessages()
    {
        using (var bar = new AppBarWindow()) {
            // Reading Handle itself creates it, masking missing startup registration.
            Check(bar.IsHandleCreated && !bar.Visible, "hidden display listener before the first bar command");
            Check(!bar.Command("bar 1 0 0 513"), "invalid bar height");
            Check(bar.Command("bar off") && bar.Command("bar off"), "idempotent release");
            Check(bar.IsHandleCreated && !bar.Visible, "bar off keeps the hidden display listener");
            var previous = Console.Out;
            var output = new System.IO.StringWriter();
            var data = Marshal.AllocHGlobal(24);
            try {
                Console.SetOut(output);
                Marshal.StructureToPtr(new Guid("2B84C20E-AD23-4DDF-93DB-05FFBD7EFCA5"), data, false);
                Marshal.WriteInt32(data, 16, 4);
                foreach (int state in new[] { 1, 0, 1, 1 }) {
                    Marshal.WriteInt32(data, 20, state);
                    SendMessage(bar.Handle, 0x218, new IntPtr(0x8013), data);
                }
                Check(output.ToString().Trim() == "{\"event\":\"screen-on\"}", "one display wake");
            } finally {
                Console.SetOut(previous);
                Marshal.FreeHGlobal(data);
                output.Dispose();
            }
        }
    }

    [STAThread]
    static void Main()
    {
        TestBarMessages();
        Audio.TestMixer();
        int calls = 0;
        Func<int> success = () => { calls++; return 0; };
        Check(WindowHost.EmptyTrash(0, success) == 0 && calls == 0, "empty bin must skip shell command");
        Check(WindowHost.EmptyTrash(2, success) == 0 && calls == 1, "nonempty bin");
        Check(WindowHost.EmptyTrash(null, () => unchecked((int)0x8000FFFF)) == 0, "E_UNEXPECTED");
        Check(WindowHost.EmptyTrash(2, () => unchecked((int)0x80070005)) == 1, "access denied");
        foreach (var modifier in new [] { 0x10, 0x11, 0x12, 0x5B, 0x5C }) {
            Check(WindowHost.ModifierHeld(key => (short)(key == modifier ? -32768 : 0)), "held modifier");
        }
        Check(!WindowHost.ModifierHeld(key => 1), "historical key press is not a held key");
        Check(Marshal.SizeOf(typeof(WindowHost.Input)) == (IntPtr.Size == 8 ? 40 : 28), "native INPUT size");
        foreach (byte key in new byte[] { 0x41, 0x4E }) {
            var keys = WindowHost.NotificationKeys(key);
            Check(keys.Length == 4 && keys[0].data.keyboard.key == 0x5B && keys[1].data.keyboard.key == key, "Win+A or Win+N");
            Check(keys[2].data.keyboard.key == key && keys[3].data.keyboard.key == 0x5B, "reverse key order");
            for (int i = 0; i < keys.Length; ++i)
                Check(keys[i].type == 1 && ((keys[i].data.keyboard.flags & 2) != 0) == (i >= 2), "key flags");
        }
        Console.WriteLine("Native mixer, recycle bin and shortcut checks passed");
    }
}
