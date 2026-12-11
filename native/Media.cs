using System;
using System.Collections.Generic;
using System.Text;
using System.Web.Script.Serialization;
using Windows.Foundation;
using Windows.Media.Control;

internal static class Media
{
    static GlobalSystemMediaTransportControlsSessionManager manager;
    static readonly JavaScriptSerializer Json = new JavaScriptSerializer();

    static T Wait<T>(IAsyncOperation<T> operation)
    {
        var completed = new System.Threading.Tasks.TaskCompletionSource<bool>();
        operation.Completed = (op, status) => completed.TrySetResult(true);
        if (!completed.Task.Wait(3000)) {
            operation.Cancel();
            throw new TimeoutException();
        }
        return operation.GetResults();
    }

    static bool Execute(GlobalSystemMediaTransportControlsSession session,
        GlobalSystemMediaTransportControlsSessionPlaybackInfo info, string action)
    {
        var controls = info.Controls;
        bool playing = info.PlaybackStatus == GlobalSystemMediaTransportControlsSessionPlaybackStatus.Playing;
        switch (action) {
            case "previous": return controls.IsPreviousEnabled && Wait(session.TrySkipPreviousAsync());
            case "next": return controls.IsNextEnabled && Wait(session.TrySkipNextAsync());
            case "play":
                if (playing) return true;
                if (controls.IsPlayEnabled) return Wait(session.TryPlayAsync());
                break;
            case "pause":
                if (!playing) return true;
                if (controls.IsPauseEnabled) return Wait(session.TryPauseAsync());
                break;
            default: return false;
        }
        return controls.IsPlayPauseToggleEnabled && Wait(session.TryTogglePlayPauseAsync());
    }

    static object Run(string line)
    {
        if (manager == null) manager = Wait(GlobalSystemMediaTransportControlsSessionManager.RequestAsync());
        var session = manager.GetCurrentSession();
        if (session == null) return new { };
        var info = session.GetPlaybackInfo();
        string source = session.SourceAppUserModelId;
        if (line != "status") {
            var command = Json.Deserialize<Dictionary<string,string>>(line);
            if (command["source"] != source) return new { ok = false };
            return new { ok = Execute(session, info, command["action"]) };
        }
        string title = "", artist = "", album = "";
        try {
            var track = Wait(session.TryGetMediaPropertiesAsync());
            title = track.Title;
            artist = track.Artist;
            album = track.AlbumTitle;
        } catch { /* Some sessions expose transport controls without metadata. */ }
        var c = info.Controls;
        bool playing = info.PlaybackStatus == GlobalSystemMediaTransportControlsSessionPlaybackStatus.Playing;
        double duration = 0;
        try {
            var timeline = session.GetTimelineProperties();
            duration = Math.Max(0, (timeline.EndTime - timeline.StartTime).TotalSeconds);
        } catch { /* Live streams may not expose a timeline. */ }
        return new { source, title, artist, album, duration, status = info.PlaybackStatus.ToString(), playing, previous = c.IsPreviousEnabled, next = c.IsNextEnabled,
            play = c.IsPlayEnabled || c.IsPlayPauseToggleEnabled, pause = c.IsPauseEnabled || c.IsPlayPauseToggleEnabled };
    }

    static void Main()
    {
        Console.InputEncoding = Console.OutputEncoding = new UTF8Encoding(false);
        string line;
        while ((line = Console.ReadLine()) != null) {
            object result;
            try { result = Run(line); }
            catch (Exception) { manager = null; result = new { error = true }; }
            Console.WriteLine(Json.Serialize(result));
        }
    }
}
