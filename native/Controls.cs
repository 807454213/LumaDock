using System;
using System.Collections.Generic;
using System.Collections.Concurrent;
using System.Globalization;
using System.Runtime.InteropServices;
using System.Text;
using System.Threading;
using System.Web.Script.Serialization;
using Windows.Devices.Radios;
using Windows.Foundation;

internal static class Controls
{
    [ComImport, Guid("BCDE0395-E52F-467C-8E3D-C4579291692E")]
    class MMDeviceEnumerator {}

    [ComImport, Guid("A95664D2-9614-4F35-A746-DE8DB63617E6"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    interface IMMDeviceEnumerator
    {
        void EnumAudioEndpoints(int flow, uint stateMask, out IntPtr devices);
        void GetDefaultAudioEndpoint(int flow, int role, out IMMDevice device);
    }

    [ComImport, Guid("D666063F-1587-4E43-81F1-B948E807363F"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    interface IMMDevice
    {
        void Activate(ref Guid iid, uint context, IntPtr parameters, [MarshalAs(UnmanagedType.IUnknown)] out object endpoint);
    }

    static T WaitAsync<T>(IAsyncOperation<T> operation, int timeoutMs)
    {
        if (operation.Status == AsyncStatus.Started) {
            using (var done = new ManualResetEventSlim(false)) {
                operation.Completed = delegate {
                    // Cancellation may complete after the wait handle has been disposed.
                    try { done.Set(); } catch (ObjectDisposedException) {}
                };
                if (operation.Status == AsyncStatus.Started && !done.Wait(timeoutMs)) {
                    operation.Cancel();
                    throw new TimeoutException("radio-timeout");
                }
            }
        }
        if (operation.Status != AsyncStatus.Completed) {
            throw operation.ErrorCode ?? new InvalidOperationException("radio-failed");
        }
        return operation.GetResults();
    }

    static bool? GetRadioState(IReadOnlyList<Radio> devices, RadioKind kind)
    {
        bool? state = null;
        foreach (var device in devices) {
            if (device.Kind != kind) continue;
            if (device.State == RadioState.On) return true;
            if (device.State == RadioState.Off || device.State == RadioState.Disabled) state = false;
        }
        return state;
    }

    static IReadOnlyList<Radio> watched;
    static bool dual;

    static void RadioChanged(Radio sender, object args)
    {
        try { Console.WriteLine("{\"event\":\"radios\"}"); } catch (System.IO.IOException) {}
    }

    static void WatchRadios(IReadOnlyList<Radio> devices)
    {
        if (watched != null) foreach (var device in watched) {
            try { device.StateChanged -= RadioChanged; } catch (Exception) {}
        }
        watched = devices;
        foreach (var device in devices) {
            try { device.StateChanged += RadioChanged; } catch (Exception) {}
        }
    }

    static object RunRadio(string command, int value, bool valid)
    {
        bool? wifi = null;
        bool? bluetooth = null;
        string error = null;
        try {
            if (!valid) return new { wifi, bluetooth, error = "invalid-command" };
            var devices = WaitAsync(Radio.GetRadiosAsync(), 8000);
            if (dual) WatchRadios(devices);
            wifi = GetRadioState(devices, RadioKind.WiFi);
            bluetooth = GetRadioState(devices, RadioKind.Bluetooth);

            if (command == "wifi" || command == "bluetooth") {
                RadioKind kind = command == "wifi" ? RadioKind.WiFi : RadioKind.Bluetooth;
                RadioState wanted = value == 1 ? RadioState.On : RadioState.Off;
                var targets = new List<Radio>();
                bool needsChange = false;
                foreach (var device in devices) {
                    if (device.Kind != kind) continue;
                    targets.Add(device);
                    if (device.State != wanted) needsChange = true;
                }
                if (targets.Count == 0) {
                    error = "no-device";
                } else if (needsChange) {
                    // Only an explicit change may display the Windows permission prompt.
                    RadioAccessStatus access = WaitAsync(Radio.RequestAccessAsync(), 15000);
                    if (access != RadioAccessStatus.Allowed) {
                        error = "access-denied";
                    } else {
                        foreach (var device in targets) {
                            if (device.State == wanted) continue;
                            RadioAccessStatus status = WaitAsync(device.SetStateAsync(wanted), 15000);
                            if (status != RadioAccessStatus.Allowed) error = "change-denied";
                        }
                        wifi = GetRadioState(devices, RadioKind.WiFi);
                        bluetooth = GetRadioState(devices, RadioKind.Bluetooth);
                    }
                }
            }
        } catch (TypeLoadException) {
            error = "unavailable";
        } catch (COMException) {
            error = "unavailable";
        } catch (Exception) {
            error = "operation-failed";
        }
        return new { wifi, bluetooth, error };
    }

    static void Audio(string command, int value, out int? volume, out bool? muted)
    {
        volume = null;
        muted = null;
        IMMDeviceEnumerator devices = null;
        IMMDevice device = null;
        object endpoint = null;
        try {
            // Resolve the default multimedia playback device afresh after USB/Bluetooth changes.
            devices = (IMMDeviceEnumerator)new MMDeviceEnumerator();
            devices.GetDefaultAudioEndpoint(0, 1, out device);
            var iid = typeof(IAudioEndpointVolume).GUID;
            device.Activate(ref iid, 23, IntPtr.Zero, out endpoint);
            var audio = (IAudioEndpointVolume)endpoint;
            if (command == "volume") audio.SetMasterVolumeLevelScalar(value / 100f, IntPtr.Zero);
            if (command == "mute") audio.SetMute(value != 0, IntPtr.Zero);
            EndpointVolume.Read(audio, out volume, out muted);
        } finally {
            if (endpoint != null) Marshal.ReleaseComObject(endpoint);
            if (device != null) Marshal.ReleaseComObject(device);
            if (devices != null) Marshal.ReleaseComObject(devices);
        }
    }

    static object Run(string line)
    {
        string[] parts = line.Split(new[] { ' ' }, StringSplitOptions.RemoveEmptyEntries);
        string command = parts.Length == 0 ? "" : parts[0];
        int value = 0;

        if (command == "radios" || command == "wifi" || command == "bluetooth") {
            bool radioValid = (command == "radios" && parts.Length == 1) ||
                ((command == "wifi" || command == "bluetooth") && parts.Length == 2 &&
                int.TryParse(parts[1], NumberStyles.None, CultureInfo.InvariantCulture, out value) &&
                value >= 0 && value <= 1);
            return RunRadio(command, value, radioValid);
        }

        int? volume = null;
        bool? muted = null;
        var errors = new List<string>();
        bool valid = (command == "get" && parts.Length == 1) ||
            ((command == "volume" || command == "mute") && parts.Length == 2 &&
            int.TryParse(parts[1], NumberStyles.None, CultureInfo.InvariantCulture, out value) &&
            value >= 0 && value <= (command == "mute" ? 1 : 100));
        if (!valid) {
            command = "get";
            errors.Add("命令或数值无效");
        }
        try { Audio(command, value, out volume, out muted); }
        catch (Exception e) { errors.Add("音频控制不可用：" + e.Message); }
        return new { volume, muted, error = errors.Count == 0 ? null : string.Join("；", errors) };
    }

    // A hung WinRT prompt can occupy only its own lane. Never wait for a free
    // slot on the reader thread. The parent already coalesces writes per lane.
    static BlockingCollection<Tuple<long, string>> StartLane()
    {
        var queue = new BlockingCollection<Tuple<long, string>>(1);
        var worker = new Thread(() => {
            var json = new JavaScriptSerializer();
            foreach (var request in queue.GetConsumingEnumerable()) {
                object result;
                try { result = Run(request.Item2); } catch (Exception) { result = null; }
                try { Console.WriteLine(json.Serialize(new { id = request.Item1, result })); }
                catch (System.IO.IOException) { break; }
            }
        }) { IsBackground = true };
        worker.SetApartmentState(ApartmentState.MTA);
        worker.Start();
        return queue;
    }

    static void ServeBoth()
    {
        var audio = StartLane();
        var radios = StartLane();
        string line;
        while ((line = Console.ReadLine()) != null) {
            string[] parts = line.Split(new[] { ' ' }, 3);
            long id;
            if (parts.Length != 3 || !long.TryParse(parts[0], out id)) continue;
            var lane = parts[1] == "radio" ? radios : audio;
            if (!lane.TryAdd(Tuple.Create(id, parts[2])))
                Console.WriteLine("{\"id\":" + id + ",\"result\":null}");
        }
    }

    [MTAThread]
    static void Main(string[] args)
    {
        PipeConsole.Connect();
        dual = Array.IndexOf(args, "--dual") >= 0;
        if (dual) { ServeBoth(); return; }
        var json = new JavaScriptSerializer();
        string line;
        while ((line = Console.ReadLine()) != null) Console.WriteLine(json.Serialize(Run(line)));
    }
}
